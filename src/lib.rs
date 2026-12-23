#![recursion_limit = "512"]
#![deny(warnings)]

mod agent_cli;
pub mod analyzer;
pub mod app;
pub mod cli;
pub mod config;
pub mod crypto;
pub mod domain;
pub mod embed;
pub mod error;
mod failure_codes;
pub mod guard;
pub mod json;
pub mod platform;
mod section;
pub mod service;
mod session;
pub mod stage;
mod stem;
pub mod store;
pub mod time_utc;

pub const CONTRACT_VERSION: u32 = 1;
pub const BUILD_COMMIT: &str = env!("AKE_BUILD_COMMIT");
pub const ANALYZER_VERSION: &str = "ake-lex-1";
pub const SEMANTIC_MODEL: &str = "static_embedding_int8";
pub const SCHEMA_SQL_VERSION: i64 = 1;
