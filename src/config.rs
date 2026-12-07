//! Explicit absolute configuration. There is no cwd or home fallback.

use crate::error::{Error, Result, invalid};
use crate::json::{self, Value};
use crate::platform;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub data_root: PathBuf,
    pub endpoint: String,
    pub credential_file: PathBuf,
    pub semantic_enabled: bool,
    /// The int8 embedding table; its `tokenizer.json` lies beside it.
    pub embedding_model: Option<PathBuf>,
    /// How an agent on this machine runs the engine: `ake` when that is on
    /// PATH, else the path of the executable. Messages to agents name it.
    pub command: String,
    pub max_results: i64,
    pub max_output_bytes: i64,
    pub deadline_ms: i64,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_absolute() {
            return Err(invalid("config", "Configuration path must be absolute."));
        }
        platform::reject_reparse(path)?;
        let bytes = std::fs::read(path).map_err(|error| {
            Error::new(
                crate::error::Code::InvalidInput,
                "config",
                "Configuration file could not be read.",
            )
            .with_cause("io", error.to_string())
        })?;
        let document = json::parse(&bytes)?;
        Self::from_value(&document)
    }

    pub fn from_value(document: &Value) -> Result<Self> {
        json::reject_unknown(
            document,
            &[
                "schema_version",
                "data_root",
                "endpoint",
                "credential_file",
                "semantic_enabled",
                "embedding_model",
                "command",
                "max_results",
                "max_output_bytes",
                "deadline_ms",
            ],
            "config",
        )?;
        let version = json::require(document, "schema_version", "config")?.as_i64();
        if version != Some(1) {
            return Err(invalid("config", "Unsupported configuration schema."));
        }
        let data_root = absolute_field(document, "data_root")?;
        let credential_file = absolute_field(document, "credential_file")?;
        let endpoint = json::string_field(document, "endpoint", "config")?.to_string();
        if !platform::endpoint_is_local(&endpoint) {
            return Err(invalid(
                "config",
                "Endpoint must be a local named pipe or an absolute unix socket.",
            ));
        }
        let semantic_enabled = json::require(document, "semantic_enabled", "config")?
            .as_bool()
            .ok_or_else(|| invalid("config", "semantic_enabled must be a boolean."))?;
        let embedding_model = match document.get("embedding_model") {
            None | Some(Value::Null) => None,
            Some(_) => Some(absolute_field(document, "embedding_model")?),
        };
        if semantic_enabled && embedding_model.is_none() {
            return Err(invalid(
                "config",
                "semantic_enabled needs embedding_model, the path of the embedding table.",
            ));
        }
        let command = match document.get("command") {
            None | Some(Value::Null) => "ake".to_string(),
            Some(value) => value
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| invalid("config", "command must be a non-empty string."))?
                .to_string(),
        };
        let max_results = bounded(document, "max_results", 1, 100)?;
        let max_output_bytes = bounded(document, "max_output_bytes", 1024, 262_144)?;
        let deadline_ms = bounded(document, "deadline_ms", 1, 30_000)?;
        Ok(Self {
            data_root,
            endpoint,
            credential_file,
            semantic_enabled,
            embedding_model,
            command,
            max_results,
            max_output_bytes,
            deadline_ms,
        })
    }
}

fn absolute_field(document: &Value, key: &str) -> Result<PathBuf> {
    let text = json::string_field(document, key, "config")?;
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(invalid(
            "config",
            format!("{key} must be an absolute path."),
        ));
    }
    Ok(path)
}

fn bounded(document: &Value, key: &str, min: i64, max: i64) -> Result<i64> {
    let value = json::require(document, key, "config")?
        .as_i64()
        .ok_or_else(|| invalid("config", format!("{key} must be an integer.")))?;
    if !(min..=max).contains(&value) {
        return Err(invalid(
            "config",
            format!("{key} is outside the allowed range."),
        ));
    }
    Ok(value)
}
