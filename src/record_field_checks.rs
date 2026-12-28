//! Structural checks for contract objects accepted by the runtime.
//! The offline JSON Schema remains the cross-language definition.

use crate::base64::evidence_bytes;
use crate::error::{Result, invalid};
use crate::hashes_and_random_ids;
use crate::json::{self, Value};
use crate::secret_detection;
use crate::time_utc;

pub fn id(value: &str, stage: &'static str) -> Result<()> {
    if value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        Ok(())
    } else {
        Err(invalid(
            stage,
            "Identifier must be 32 lowercase hexadecimal characters.",
        ))
    }
}

pub fn sha256_hex(value: &str, stage: &'static str) -> Result<()> {
    if value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        Ok(())
    } else {
        Err(invalid(
            stage,
            "Digest must be 64 lowercase hexadecimal characters.",
        ))
    }
}

pub fn rank(classification: &str) -> Result<u8> {
    match classification {
        "private" => Ok(3),
        "restricted" => Ok(2),
        "public" => Ok(1),
        _ => Err(invalid(
            "classification",
            "Classification is not recognized.",
        )),
    }
}

pub fn strongest<'a>(left: &'a str, right: &'a str) -> Result<&'a str> {
    if rank(left)? >= rank(right)? {
        Ok(left)
    } else {
        Ok(right)
    }
}

#[derive(Debug, Clone)]
pub struct EvidenceDoc {
    pub evidence_id: String,
    pub classification: String,
    pub body: String,
    pub body_sha256: String,
    pub media_type: String,
    pub source_json: String,
    pub encoding: String,
    pub created_at: String,
    pub raw: Vec<u8>,
}

pub fn parse_evidence(value: &Value, namespace_id: &str) -> Result<EvidenceDoc> {
    json::reject_unknown(
        value,
        &[
            "schema_version",
            "object_type",
            "namespace_id",
            "evidence_id",
            "classification",
            "body",
            "body_sha256",
            "media_type",
            "source",
            "created_at",
            "encoding",
        ],
        "evidence",
    )?;
    require_version(value, "evidence")?;
    require_type(value, "evidence")?;
    if json::string_field(value, "namespace_id", "evidence")? != namespace_id {
        return Err(invalid(
            "evidence",
            "Evidence namespace does not match the operation.",
        ));
    }
    let evidence_id = json::string_field(value, "evidence_id", "evidence")?.to_string();
    id(&evidence_id, "evidence")?;
    let classification = json::string_field(value, "classification", "evidence")?.to_string();
    rank(&classification)?;
    let body = json::string_field(value, "body", "evidence")?.to_string();
    if body.is_empty() || body.chars().count() > 5_592_408 {
        return Err(invalid(
            "evidence",
            "Evidence body length is outside the schema.",
        ));
    }
    let encoding = json::string_field(value, "encoding", "evidence")?.to_string();
    let raw = evidence_bytes(&encoding, &body)?;
    if raw.len() > 4 * 1024 * 1024 {
        return Err(invalid("evidence", "Decoded evidence exceeds 4 MiB."));
    }
    if secret_detection::looks_like_secret(&body)
        || secret_detection::looks_like_secret(&String::from_utf8_lossy(&raw))
    {
        return Err(invalid(
            "capture",
            "Evidence matches a credential pattern and was not stored.",
        ));
    }
    let body_sha256 = json::string_field(value, "body_sha256", "evidence")?.to_string();
    sha256_hex(&body_sha256, "evidence")?;
    if body_sha256 != hashes_and_random_ids::hex_encode(&hashes_and_random_ids::sha256(&raw)) {
        return Err(invalid(
            "evidence",
            "Evidence digest does not match the body.",
        ));
    }
    let media_type = json::string_field(value, "media_type", "evidence")?.to_string();
    if media_type.is_empty() || media_type.len() > 128 {
        return Err(invalid("evidence", "Media type length is invalid."));
    }
    let source = json::require(value, "source", "evidence")?;
    validate_source(source)?;
    let created_at = json::string_field(value, "created_at", "evidence")?.to_string();
    time_utc::parse(&created_at)?;
    Ok(EvidenceDoc {
        evidence_id,
        classification,
        body,
        body_sha256,
        media_type,
        source_json: source.canonical(),
        encoding,
        created_at,
        raw,
    })
}

fn validate_source(value: &Value) -> Result<()> {
    json::reject_unknown(
        value,
        &["kind", "uri", "captured_at", "source_version"],
        "evidence",
    )?;
    let kind = json::string_field(value, "kind", "evidence")?;
    if !matches!(
        kind,
        "web" | "document" | "command" | "observation" | "code"
    ) {
        return Err(invalid("evidence", "Source kind is not recognized."));
    }
    let uri = json::string_field(value, "uri", "evidence")?;
    if uri.is_empty() || uri.chars().count() > 2048 {
        return Err(invalid("evidence", "Source URI length is invalid."));
    }
    time_utc::parse(json::string_field(value, "captured_at", "evidence")?)?;
    match json::require(value, "source_version", "evidence")? {
        Value::Null => Ok(()),
        Value::String(text) if !text.is_empty() && text.chars().count() <= 256 => Ok(()),
        _ => Err(invalid(
            "evidence",
            "source_version must be a short string or null.",
        )),
    }
}

pub fn require_version(value: &Value, stage: &'static str) -> Result<()> {
    if json::require(value, "schema_version", stage)?.as_i64() == Some(1) {
        Ok(())
    } else {
        Err(invalid(stage, "schema_version must be 1."))
    }
}

pub fn require_type(value: &Value, expected: &str) -> Result<()> {
    if json::string_field(value, "object_type", "object")? == expected {
        Ok(())
    } else {
        Err(invalid(
            "object",
            "object_type does not match the operation.",
        ))
    }
}
