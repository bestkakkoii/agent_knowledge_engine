use crate::hashes_and_random_ids::{hex_encode, platform_random};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    static TRACE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// 32 lowercase hex characters, the wire form of a UUIDv7.
pub fn valid_trace(text: &str) -> bool {
    text.len() == 32
        && text.bytes().any(|byte| byte != b'0')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A UUIDv7, as 32 lowercase hex characters with no hyphens.
pub fn trace_id() -> String {
    let mut bytes = [0_u8; 16];
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let millis = elapsed.as_millis() as u64;
    let random_error = platform_random(&mut bytes).err();
    if random_error.is_some() {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let mut hash = Sha256::new();
        hash.update(elapsed.as_nanos().to_be_bytes());
        hash.update(std::process::id().to_be_bytes());
        hash.update(SEQUENCE.fetch_add(1, Ordering::Relaxed).to_be_bytes());
        bytes.copy_from_slice(&hash.finalize()[..16]);
    }
    bytes[0] = (millis >> 40) as u8;
    bytes[1] = (millis >> 32) as u8;
    bytes[2] = (millis >> 24) as u8;
    bytes[3] = (millis >> 16) as u8;
    bytes[4] = (millis >> 8) as u8;
    bytes[5] = millis as u8;
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let id = hex_encode(&bytes);
    if let Some(error) = random_error {
        eprintln!("trace_id={id} code=ake.os.call_rejected op=os_random detail text={error:?}");
    }
    id
}

pub enum TraceChoice {
    Ready(String),
    /// `provided` was not 32 lowercase hex characters.
    Replaced {
        id: String,
        provided: String,
    },
}

/// `--trace-id` wins over `TRACE_ID`. Neither one means a new id, quietly.
/// A present but unusable id is replaced; the caller logs that.
pub fn adopt_trace(explicit: Option<&str>, env_value: Option<&str>) -> TraceChoice {
    if let Some(value) = explicit.or_else(|| env_value.filter(|value| !value.is_empty())) {
        if valid_trace(value) {
            return TraceChoice::Ready(value.to_string());
        }
        return TraceChoice::Replaced {
            id: trace_id(),
            provided: value.to_string(),
        };
    }
    TraceChoice::Ready(trace_id())
}

pub fn set_trace(id: String) {
    TRACE.with(|slot| *slot.borrow_mut() = id);
}

pub fn current_trace() -> String {
    TRACE.with(|slot| slot.borrow().clone())
}

/// The id of this call, creating one when the process has none yet.
pub fn current_or_new() -> String {
    let current = current_trace();
    if valid_trace(&current) {
        return current;
    }
    let id = trace_id();
    set_trace(id.clone());
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_trace_is_replaced_and_generated_traces_are_distinct() {
        let zero = "0".repeat(32);
        let TraceChoice::Replaced { id, provided } = adopt_trace(None, Some(&zero)) else {
            panic!("a zero trace must be replaced");
        };
        assert_eq!(provided, zero);
        assert!(valid_trace(&id));
        assert_eq!(&id[12..13], "7");
        assert_ne!(id, trace_id());
    }
}
