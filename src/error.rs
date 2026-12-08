//! Failures. The wire form is the response-contract envelope; `Code` is the class.

use crate::failure_codes;
use crate::json::Value;
use std::fmt;
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    InvalidInput,
    CapabilityUnavailable,
    NotFound,
    AccessDenied,
    Conflict,
    Unavailable,
    CorruptData,
    BudgetExceeded,
    Internal,
}

impl Code {
    pub fn exit_code(self) -> i32 {
        match self {
            // usage
            Self::InvalidInput => 2,
            // refused: a valid request the state or a rule refuses
            Self::CapabilityUnavailable | Self::Conflict | Self::BudgetExceeded => 3,
            // not_found and denied share exit 4; the code tells them apart
            Self::NotFound | Self::AccessDenied => 4,
            // unavailable
            Self::Unavailable => 6,
            // internal, including a broken store invariant
            Self::CorruptData | Self::Internal => 1,
        }
    }
}

/// One layer below the responder. Root first when several are carried.
#[derive(Debug, Clone)]
pub struct Cause {
    pub layer: String,
    pub code: String,
    pub op: String,
    pub text: String,
}

impl Cause {
    fn value(&self) -> Value {
        let mut fields = vec![
            ("code".to_string(), Value::from(self.code.as_str())),
            ("layer".to_string(), Value::from(self.layer.as_str())),
            ("op".to_string(), Value::from(self.op.as_str())),
        ];
        if !self.text.is_empty() {
            fields.push((
                "detail".to_string(),
                Value::object([("text", Value::from(truncate(&self.text, 2048)))]),
            ));
        }
        Value::Object(fields)
    }
}

#[derive(Debug, Clone)]
pub struct Error {
    pub code: Code,
    /// `ake.domain.reason`, stable for this class, stage and message.
    pub stable: &'static str,
    pub stage: &'static str,
    pub message: String,
    pub retryable: bool,
    pub cause: Vec<Cause>,
}

impl Error {
    pub fn new(code: Code, stage: &'static str, message: impl Into<String>) -> Self {
        let message = message.into();
        let stable = failure_codes::code_of(code, stage, &message);
        Self {
            code,
            stable,
            stage,
            message,
            retryable: matches!(code, Code::Unavailable),
            cause: Vec::new(),
        }
    }

    /// A lower layer that is not an [`Error`]: the operating system, or a named fact.
    pub fn with_cause(mut self, code: impl Into<String>, message: impl Into<String>) -> Self {
        let code = code.into();
        let message = truncate(&message.into(), 2048);
        let (layer, op, stable) = if code == "io" || code == "os_random" || code == "storage" {
            ("OS".to_string(), code, "ake.os.call_rejected".to_string())
        } else if let Some(rest) = code.strip_prefix("ake.") {
            let op = rest.to_string();
            let stable = leak_or_known(&code);
            ("ake".to_string(), op, stable)
        } else {
            let stable = leak_or_known(&code);
            ("ake".to_string(), code, stable)
        };
        self.cause.push(Cause {
            layer,
            code: stable,
            op,
            text: message,
        });
        self
    }

    /// Append a lower `Error` without dropping the entries it already carries.
    pub fn with_error(mut self, inner: &Error) -> Self {
        self.cause.extend(inner.cause.clone());
        self.cause.push(Cause {
            layer: "ake".to_string(),
            code: inner.stable.to_string(),
            op: inner.stage.to_string(),
            text: inner.message.clone(),
        });
        self
    }

    /// Keep the operation failure and attach the cleanup outcome beside it.
    pub fn with_cleanup(mut self, cleanup: &str) -> Self {
        self.cause.push(Cause {
            layer: "ake".to_string(),
            code: "ake.output.cleanup_failed".to_string(),
            op: "cleanup".to_string(),
            text: truncate(cleanup, 2048),
        });
        self
    }

    pub fn envelope(&self, trace_id: &str) -> Value {
        let mut fields = vec![
            (
                "cause".to_string(),
                Value::Array(self.cause.iter().map(Cause::value).collect()),
            ),
            ("code".to_string(), Value::from(self.stable)),
            (
                "detail".to_string(),
                Value::object([("text", Value::from(truncate(&self.message, 2048)))]),
            ),
            ("ok".to_string(), Value::Bool(false)),
            ("op".to_string(), Value::from(self.stage)),
            ("trace_id".to_string(), Value::from(trace_id)),
        ];
        fields.sort_by(|left, right| left.0.cmp(&right.0));
        Value::Object(fields)
    }
}

/// A cause code that is already registered stays; any other observed token is
/// `ake.os.call_rejected` so the registry is not grown from input.
fn leak_or_known(code: &str) -> String {
    if failure_codes::ALL.iter().any(|item| item.code == code) {
        code.to_string()
    } else {
        "ake.os.call_rejected".to_string()
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        invalid("io", error.to_string())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} at {}: {}",
            self.stable, self.stage, self.message
        )
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn truncate(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

pub fn invalid(stage: &'static str, message: impl Into<String>) -> Error {
    Error::new(Code::InvalidInput, stage, message)
}

pub fn denied(stage: &'static str) -> Error {
    Error::new(Code::AccessDenied, stage, "Operation is not granted.")
}

pub fn missing(stage: &'static str) -> Error {
    Error::new(Code::NotFound, stage, "Record is not available.")
}

pub fn conflict(stage: &'static str, message: impl Into<String>) -> Error {
    Error::new(Code::Conflict, stage, message)
}

pub fn unavailable(stage: &'static str, message: impl Into<String>) -> Error {
    Error::new(Code::Unavailable, stage, message)
}

pub fn corrupt(stage: &'static str, message: impl Into<String>) -> Error {
    Error::new(Code::CorruptData, stage, message)
}

pub fn internal(stage: &'static str, message: impl Into<String>) -> Error {
    Error::new(Code::Internal, stage, message)
}

pub fn success_envelope(trace_id: &str, data: &Value) -> Value {
    Value::object([
        ("data", data.clone()),
        ("ok", Value::Bool(true)),
        ("trace_id", Value::from(trace_id)),
    ])
}

/// `--json` and engine commands write one envelope on stdout. Plain agent
/// commands write the code, the trace id and the cause chain on stderr.
pub fn write_failure(error: &Error, trace_id: &str, json: bool) {
    present(&error.envelope(trace_id), json);
}

/// Render a failure envelope. `json` selects stdout; otherwise stderr.
pub fn present(envelope: &Value, json: bool) {
    if json {
        write_stdout(envelope);
        return;
    }
    let code = text_of(envelope, "code");
    let trace_id = text_of(envelope, "trace_id");
    let op = text_of(envelope, "op");
    let mut err = io::stderr().lock();
    let _ = writeln!(err, "error code={code} trace_id={trace_id} op={op}");
    if let Some(text) = nested_text(envelope, "detail") {
        let _ = writeln!(err, "detail text={}", quote(text));
    }
    if let Some(causes) = envelope.get("cause").and_then(Value::as_array) {
        for cause in causes {
            let _ = writeln!(
                err,
                "cause layer={} code={} op={}",
                quote(&text_of(cause, "layer")),
                text_of(cause, "code"),
                text_of(cause, "op")
            );
            if let Some(text) = nested_text(cause, "detail") {
                let _ = writeln!(err, "detail text={}", quote(text));
            }
        }
    }
}

/// A caller-supplied trace id was unusable and has been replaced.
pub fn log_replaced(trace_id: &str, provided: &str) {
    let shown = truncate(provided, 128);
    eprintln!(
        "trace_id={trace_id} code=ake.trace.replaced detail text={}",
        quote(&shown)
    );
}

fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn nested_text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    let text = value.get(key)?.get("text")?.as_str()?;
    if text.is_empty() { None } else { Some(text) }
}

pub fn write_stdout(value: &Value) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(value.canonical().as_bytes());
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Exit code of a failure envelope. An unknown code is an internal failure.
pub fn exit_of_envelope(envelope: &Value) -> i32 {
    envelope
        .get("code")
        .and_then(Value::as_str)
        .map(failure_codes::exit_of)
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_exits_follow_the_contract() {
        assert_eq!(Code::InvalidInput.exit_code(), 2);
        assert_eq!(Code::CapabilityUnavailable.exit_code(), 3);
        assert_eq!(Code::Conflict.exit_code(), 3);
        assert_eq!(Code::BudgetExceeded.exit_code(), 3);
        assert_eq!(Code::NotFound.exit_code(), 4);
        assert_eq!(Code::AccessDenied.exit_code(), 4);
        assert_eq!(Code::Unavailable.exit_code(), 6);
        assert_eq!(Code::CorruptData.exit_code(), 1);
        assert_eq!(Code::Internal.exit_code(), 1);
    }

    #[test]
    fn envelope_is_root_first_and_carries_the_stable_code() {
        let inner = invalid("json", "Expected a JSON object.").with_cause("io", "broken pipe");
        let error = unavailable("broker", "The frame could not be read.").with_error(&inner);
        assert_eq!(error.cause[0].layer, "OS");
        assert_eq!(error.cause[0].code, "ake.os.call_rejected");
        assert_eq!(error.cause[1].code, inner.stable);
        assert!(error.cause[1].code.starts_with("ake.json."));
        let envelope = error.envelope("0123456789abcdef0123456789abcdef");
        assert_eq!(envelope.get("ok").and_then(Value::as_bool), Some(false));
        assert_eq!(
            envelope.get("code").and_then(Value::as_str),
            Some(error.stable)
        );
        assert_eq!(envelope.get("op").and_then(Value::as_str), Some("broker"));
        assert_eq!(
            envelope
                .get("detail")
                .and_then(|detail| detail.get("text"))
                .and_then(Value::as_str),
            Some("The frame could not be read.")
        );
        assert_eq!(exit_of_envelope(&envelope), 6);
        assert_eq!(
            exit_of_envelope(&Value::object([("code", Value::from("nope"))])),
            1
        );
        let success = success_envelope("0123456789abcdef0123456789abcdef", &Value::from("ok"));
        assert_eq!(success.get("ok").and_then(Value::as_bool), Some(true));
    }

    #[test]
    fn an_unregistered_cause_token_does_not_grow_the_registry() {
        let error =
            conflict("store", "The data root is not empty.").with_cause("generation", "stale");
        assert_eq!(error.cause[0].code, "ake.os.call_rejected");
        assert_eq!(error.cause[0].op, "generation");
    }
}
