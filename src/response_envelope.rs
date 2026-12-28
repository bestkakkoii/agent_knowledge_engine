use crate::error::{Error, text_of, truncate};
use crate::failure_codes;
use crate::json::Value;
use std::io::{self, Write};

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
    let version = text_of(envelope, "version");
    let mut err = io::stderr().lock();
    let _ = writeln!(
        err,
        "error code={code} trace_id={trace_id} op={op} version={version}"
    );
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
            if let Some(code) = cause
                .get("detail")
                .and_then(|detail| detail.get("native_code"))
                .and_then(Value::as_i64)
            {
                let _ = writeln!(err, "detail native_code={code}");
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
