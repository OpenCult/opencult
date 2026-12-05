//! The one place OpenCult manifest logic lives.
//!
//! Compiled natively for the CLI and to WASM for the website and cloud providers,
//! so every surface reads a manifest exactly the same way.

pub mod condition;
pub mod diagnostics;
pub mod flow;
pub mod generate;
pub mod manifest;
pub mod resolve;
pub mod template;
pub mod validate;

pub use diagnostics::{Diagnostic, Severity};
pub use manifest::Manifest;

/// The only manifest schema version this crate understands.
pub const SCHEMA_VERSION: &str = "opencult/v0";

/// The manifest's file name inside a listing directory.
pub const MANIFEST_FILE: &str = "opencult.toml";

/// Parse a manifest without semantic checks.
pub fn parse(src: &str) -> Result<Manifest, Diagnostic> {
    toml::from_str(src).map_err(|e| Diagnostic::error("", e.to_string().trim_end()))
}

/// Parse and validate. Returns the manifest when it parsed, plus every diagnostic found.
pub fn check(src: &str) -> (Option<Manifest>, Vec<Diagnostic>) {
    match parse(src) {
        Ok(m) => {
            let d = validate::validate(&m);
            (Some(m), d)
        }
        Err(e) => (None, vec![e]),
    }
}

/// JSON Schema for `opencult.toml`, generated from the Rust types so the two never drift.
pub fn json_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Manifest)).expect("schema serializes")
}
