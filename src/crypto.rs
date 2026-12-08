use crate::error::{Error, Result, invalid};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    static TRACE: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(bytes);
    let mut out = [0_u8; 32];
    out.copy_from_slice(&digest);
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_decode(text: &str) -> Result<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid(
            "hex",
            "Expected lowercase or uppercase hexadecimal.",
        ));
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let high = hex_value(bytes[index]);
        let low = hex_value(bytes[index + 1]);
        out.push((high << 4) | low);
        index += 2;
    }
    Ok(out)
}

fn hex_value(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => 0,
    }
}

pub fn random_id() -> Result<String> {
    let mut bytes = [0_u8; 16];
    fill_random(&mut bytes)?;
    Ok(hex_encode(&bytes))
}

/// 32 lowercase hex characters, the wire form of a UUIDv7.
pub fn valid_trace(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A UUIDv7, as 32 lowercase hex characters with no hyphens.
pub fn trace_id() -> Result<String> {
    let mut bytes = [0_u8; 16];
    fill_random(&mut bytes)?;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0);
    bytes[0] = (millis >> 40) as u8;
    bytes[1] = (millis >> 32) as u8;
    bytes[2] = (millis >> 24) as u8;
    bytes[3] = (millis >> 16) as u8;
    bytes[4] = (millis >> 8) as u8;
    bytes[5] = millis as u8;
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(hex_encode(&bytes))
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
pub fn adopt_trace(explicit: Option<&str>, env_value: Option<&str>) -> Result<TraceChoice> {
    if let Some(value) = explicit {
        if valid_trace(value) {
            return Ok(TraceChoice::Ready(value.to_string()));
        }
        return Ok(TraceChoice::Replaced {
            id: trace_id()?,
            provided: value.to_string(),
        });
    }
    if let Some(value) = env_value.filter(|value| !value.is_empty()) {
        if valid_trace(value) {
            return Ok(TraceChoice::Ready(value.to_string()));
        }
        return Ok(TraceChoice::Replaced {
            id: trace_id()?,
            provided: value.to_string(),
        });
    }
    Ok(TraceChoice::Ready(trace_id()?))
}

pub fn set_trace(id: String) {
    TRACE.with(|slot| *slot.borrow_mut() = id);
}

pub fn current_trace() -> String {
    TRACE.with(|slot| slot.borrow().clone())
}

/// The id of this call, creating one when the process has none yet.
pub fn current_or_new() -> Result<String> {
    let current = current_trace();
    if valid_trace(&current) {
        return Ok(current);
    }
    let id = trace_id()?;
    set_trace(id.clone());
    Ok(id)
}

pub fn random_token() -> Result<String> {
    let mut bytes = [0_u8; 32];
    fill_random(&mut bytes)?;
    Ok(hex_encode(&bytes))
}

pub fn token_hash(token: &str) -> Result<String> {
    let bytes = hex_decode(token)?;
    if bytes.len() != 32 {
        return Err(invalid("credential", "Credential token must be 256 bits."));
    }
    Ok(hex_encode(&sha256(token.as_bytes())))
}

fn fill_random(dest: &mut [u8]) -> Result<()> {
    platform_random(dest).map_err(|error| {
        Error::new(
            crate::error::Code::Unavailable,
            "random",
            "Operating system random source failed.",
        )
        .with_cause("os_random", error.to_string())
    })
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn platform_random(dest: &mut [u8]) -> std::io::Result<()> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut core::ffi::c_void,
            buffer: *mut u8,
            length: u32,
            flags: u32,
        ) -> i32;
    }
    const USE_SYSTEM_PREFERRED: u32 = 0x0000_0002;
    if dest.len() > u32::MAX as usize {
        return Err(std::io::Error::other("random buffer is too large"));
    }
    let status = unsafe {
        BCryptGenRandom(
            core::ptr::null_mut(),
            dest.as_mut_ptr(),
            dest.len() as u32,
            USE_SYSTEM_PREFERRED,
        )
    };
    if status != 0 {
        return Err(std::io::Error::other(format!(
            "BCryptGenRandom status {status}"
        )));
    }
    Ok(())
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn platform_random(dest: &mut [u8]) -> std::io::Result<()> {
    unsafe extern "C" {
        fn getrandom(buffer: *mut u8, length: usize, flags: u32) -> isize;
    }
    let mut filled = 0;
    while filled < dest.len() {
        let read = unsafe { getrandom(dest.as_mut_ptr().add(filled), dest.len() - filled, 0) };
        if read < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        filled += read as usize;
    }
    Ok(())
}

pub fn decode_base64(text: &str) -> Result<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % 4 != 0 {
        return Err(invalid(
            "base64",
            "Base64 input must be padded groups of four.",
        ));
    }
    fn value(byte: u8) -> Result<u8> {
        match byte {
            b'A'..=b'Z' => Ok(byte - b'A'),
            b'a'..=b'z' => Ok(byte - b'a' + 26),
            b'0'..=b'9' => Ok(byte - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(invalid(
                "base64",
                "Base64 input contains a non-alphabet byte.",
            )),
        }
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let mut index = 0;
    while index < bytes.len() {
        let pad = (bytes[index + 2] == b'=') as usize + (bytes[index + 3] == b'=') as usize;
        if pad == 1 && bytes[index + 2] == b'=' {
            return Err(invalid("base64", "Base64 padding is misplaced."));
        }
        if index + 4 != bytes.len() && pad != 0 {
            return Err(invalid("base64", "Base64 padding must be terminal."));
        }
        let first = value(bytes[index])?;
        let second = value(bytes[index + 1])?;
        let third = if bytes[index + 2] == b'=' {
            0
        } else {
            value(bytes[index + 2])?
        };
        let fourth = if bytes[index + 3] == b'=' {
            0
        } else {
            value(bytes[index + 3])?
        };
        out.push((first << 2) | (second >> 4));
        if pad < 2 {
            out.push((second << 4) | (third >> 2));
        }
        if pad < 1 {
            out.push((third << 6) | fourth);
        }
        index += 4;
    }
    Ok(out)
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let value = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | bytes[index + 2] as u32;
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push(ALPHABET[(value & 63) as usize] as char);
        index += 3;
    }
    let rest = bytes.len() - index;
    if rest == 1 {
        let value = (bytes[index] as u32) << 16;
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rest == 2 {
        let value = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

pub fn evidence_bytes(encoding: &str, body: &str) -> Result<Vec<u8>> {
    match encoding {
        "utf8" => Ok(body.as_bytes().to_vec()),
        "base64" => decode_base64(body),
        _ => Err(invalid("evidence", "Encoding must be utf8 or base64.")),
    }
}

/// Whether `text` holds something shaped like a credential. The shapes are
/// narrow on purpose: prose such as `risk-assessment-…` must not match.
pub fn looks_like_secret(text: &str) -> bool {
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    text.to_ascii_lowercase().contains("private key-----")
        || has_token(text, "xoxb-", 20, word)
        || has_token(text, "xoxp-", 20, word)
        || has_token(text, "AKIA", 20, |byte| {
            byte.is_ascii_uppercase() || byte.is_ascii_digit()
        })
        || has_token(text, "ghp_", 36, |byte| byte.is_ascii_alphanumeric())
        || has_token(text, "sk-", 24, word)
}

/// A `prefix` that starts a word and is followed by allowed bytes, at least
/// one of them a digit, up to `length` bytes in all.
fn has_token(text: &str, prefix: &str, length: usize, allowed: impl Fn(u8) -> bool) -> bool {
    let bytes = text.as_bytes();
    text.match_indices(prefix).any(|(index, _)| {
        let starts_word = index == 0
            || !(bytes[index - 1].is_ascii_alphanumeric()
                || matches!(bytes[index - 1], b'_' | b'-'));
        starts_word
            && bytes
                .get(index + prefix.len()..index + length)
                .is_some_and(|rest| {
                    rest.iter().all(|byte| allowed(*byte)) && rest.iter().any(u8::is_ascii_digit)
                })
    })
}

#[cfg(test)]
mod tests {
    use super::{decode_base64, encode_base64, hex_encode, looks_like_secret, sha256};

    #[test]
    fn secrets_are_found_and_prose_is_not() {
        assert!(looks_like_secret("key AKIAIOSFODNN7EXAMPLE here"));
        assert!(looks_like_secret("sk-abc123def456ghi789jkl012mno"));
        assert!(looks_like_secret(
            "ghp_0123456789abcdefghijklmnopqrstuvwxyz"
        ));
        assert!(looks_like_secret("-----BEGIN RSA PRIVATE KEY-----"));
        assert!(!looks_like_secret(
            "a risk-assessment-and-mitigation-plan-2026"
        ));
        assert!(!looks_like_secret("-----BEGIN CERTIFICATE-----"));
        // A prefix near the end of text in a multi-byte script must not panic.
        assert!(!looks_like_secret("sk-工作工作工作工作工作"));
        assert!(!looks_like_secret("做sk-"));
    }

    #[test]
    fn sha256_matches_empty_and_abc() {
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn base64_round_trip_includes_padding() {
        for sample in [b"" as &[u8], b"f", b"fo", b"foo", b"knowledge"] {
            let encoded = encode_base64(sample);
            assert_eq!(decode_base64(&encoded).expect("decode"), sample);
        }
        assert!(decode_base64("====").is_err());
    }
}
