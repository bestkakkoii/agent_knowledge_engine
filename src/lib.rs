#![recursion_limit = "512"]
#![deny(warnings)]

pub mod base64;
pub mod broker;
pub mod config;
pub mod credential_stage;
pub mod error;
mod failure_codes;
mod harness_hooks_and_kept_work;
pub mod hashes_and_random_ids;
pub mod json;
pub mod operations;
mod page_commands;
pub mod platform;
pub mod record_and_admin_commands;
pub mod record_field_checks;
pub mod response_envelope;
pub mod secret_detection;
mod section;
mod stem;
pub mod store;
pub mod stray_document_rules;
pub mod text_embedding_model;
pub mod text_tokens;
pub mod time_utc;
pub mod trace_id;

pub const CONTRACT_VERSION: u32 = 1;
pub const BUILD_COMMIT: &str = env!("ENGINE_BUILD_COMMIT");
pub const ANALYZER_VERSION: &str = "ake-lex-1";
pub const SEMANTIC_MODEL: &str = "static_embedding_int8";
pub const SCHEMA_SQL_VERSION: i64 = 1;
