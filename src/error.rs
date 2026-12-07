use crate::json::Value;
use std::fmt;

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
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::CapabilityUnavailable => "capability_unavailable",
            Self::NotFound => "not_found",
            Self::AccessDenied => "access_denied",
            Self::Conflict => "conflict",
            Self::Unavailable => "unavailable",
            Self::CorruptData => "corrupt_data",
            Self::BudgetExceeded => "budget_exceeded",
            Self::Internal => "internal_error",
        }
    }

    pub fn exit_code(self) -> i32 {
        match self {
            Self::InvalidInput => 2,
            Self::CapabilityUnavailable => 3,
            Self::NotFound => 4,
            Self::AccessDenied => 5,
            Self::Conflict => 6,
            Self::Unavailable => 7,
            Self::CorruptData => 8,
            Self::BudgetExceeded => 9,
            Self::Internal => 10,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Error {
    pub code: Code,
    pub stage: &'static str,
    pub message: String,
    pub retryable: bool,
    pub cause_code: Option<String>,
    pub cause_message: Option<String>,
}

impl Error {
    pub fn new(code: Code, stage: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            stage,
            message: message.into(),
            retryable: matches!(code, Code::Unavailable | Code::Conflict),
            cause_code: None,
            cause_message: None,
        }
    }

    pub fn with_cause(mut self, code: impl Into<String>, message: impl Into<String>) -> Self {
        self.cause_code = Some(truncate(&code.into(), 128));
        self.cause_message = Some(truncate(&message.into(), 2048));
        self
    }

    /// Keep the operation failure and attach the cleanup outcome beside it.
    pub fn with_cleanup(mut self, cleanup: &str) -> Self {
        let original = self
            .cause_message
            .clone()
            .unwrap_or_else(|| self.message.clone());
        let combined = format!("operation: {original}; cleanup: {cleanup}");
        self.cause_message = Some(truncate(&combined, 2048));
        if self.cause_code.is_none() {
            self.cause_code = Some("cleanup".to_string());
        }
        self
    }

    pub fn envelope(&self, request_id: &str) -> Value {
        let mut cause = Value::Null;
        if let (Some(code), Some(message)) = (&self.cause_code, &self.cause_message) {
            cause = Value::Object(vec![
                ("code".to_string(), Value::String(code.clone())),
                ("message".to_string(), Value::String(message.clone())),
            ]);
        }
        Value::object([
            ("schema_version", Value::from(1_i64)),
            ("object_type", Value::from("error")),
            ("request_id", Value::from(request_id)),
            ("code", Value::from(self.code.as_str())),
            ("stage", Value::from(self.stage)),
            ("message", Value::from(truncate(&self.message, 2048))),
            ("retryable", Value::Bool(self.retryable)),
            ("cause", cause),
        ])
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
            self.code.as_str(),
            self.stage,
            self.message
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
    let mut error = Error::new(Code::Conflict, stage, message);
    error.retryable = false;
    error
}

pub fn unavailable(stage: &'static str, message: impl Into<String>) -> Error {
    Error::new(Code::Unavailable, stage, message)
}

pub fn corrupt(stage: &'static str, message: impl Into<String>) -> Error {
    let mut error = Error::new(Code::CorruptData, stage, message);
    error.retryable = false;
    error
}

pub fn internal(stage: &'static str, message: impl Into<String>) -> Error {
    let mut error = Error::new(Code::Internal, stage, message);
    error.retryable = false;
    error
}

pub fn is_transient(error: &Error) -> bool {
    error.retryable
        && error.code == Code::Unavailable
        && error.cause_code.as_deref() == Some("database_busy")
}

fn not_retryable(mut error: Error) -> Error {
    error.retryable = false;
    error
}

pub fn map_db(stage: &'static str, error: impl ToString) -> Error {
    let text = error.to_string();
    let lower = text.to_ascii_lowercase();
    // A cleanup failure is not itself contention. "no transaction is active"
    // must not be retried as if the original statement were busy.
    if lower.contains("no transaction is active") || lower.contains("cannot rollback") {
        return not_retryable(
            unavailable(stage, "Storage operation failed.").with_cause("database", text),
        );
    }
    let transient = lower.contains("busy")
        || lower.contains("locked")
        || lower.contains("conflict")
        || lower.contains("snapshot is stale")
        || lower.contains("commit dependency aborted")
        || lower.contains("transaction terminated")
        || lower.contains("statements in progress");
    if transient {
        return unavailable(stage, "Storage contention prevented a durable outcome.")
            .with_cause("database_busy", text);
    }
    if lower.contains("full") || lower.contains("disk") {
        return not_retryable(
            unavailable(stage, "Storage could not accept the write.")
                .with_cause("database_full", text),
        );
    }
    if lower.contains("corrupt") || lower.contains("malformed") {
        return corrupt(stage, "Stored data failed an integrity check.")
            .with_cause("database_corrupt", text);
    }
    if lower.contains("constraint") {
        return conflict(stage, "The write conflicted with stored state.")
            .with_cause("database_constraint", text);
    }
    not_retryable(unavailable(stage, "Storage operation failed.").with_cause("database", text))
}

#[cfg(test)]
mod tests {
    use super::{Code, is_transient, map_db};

    #[test]
    fn rollback_without_a_transaction_is_not_transient() {
        let error = map_db("storage", "cannot rollback - no transaction is active");
        assert_eq!(error.code, Code::Unavailable);
        assert!(!error.retryable);
        assert!(!is_transient(&error));
        assert_eq!(error.cause_code.as_deref(), Some("database"));
        assert!(
            error
                .cause_message
                .as_deref()
                .unwrap_or("")
                .contains("cannot rollback")
        );
    }

    #[test]
    fn classified_contention_stays_retryable_beside_cleanup() {
        let error = map_db("storage", "Write-write conflict")
            .with_cleanup("phase=operation; cannot rollback - no transaction is active");
        assert!(is_transient(&error));
        let cause = error.cause_message.unwrap_or_default();
        assert!(cause.contains("Write-write conflict"));
        assert!(cause.contains("cannot rollback - no transaction is active"));
    }

    #[test]
    fn stale_snapshot_is_transient_and_constraint_is_not() {
        assert!(is_transient(&map_db(
            "storage",
            "Database snapshot is stale. You must rollback and retry the whole transaction."
        )));
        let constraint = map_db("storage", "UNIQUE constraint failed: records.key");
        assert_eq!(constraint.code, Code::Conflict);
        assert!(!constraint.retryable);
        assert!(!is_transient(&constraint));
    }
}
