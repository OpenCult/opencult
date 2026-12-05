//! The `opencult.toml` data model. See docs/03-template-spec.md.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// An OpenCult manifest: one listing, the ways to get it, and how to deploy it.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Spec version. Must be "opencult/v0".
    pub schema: String,
    pub listing: Listing,
    /// Ways to get or use this listing. At least one is required.
    #[serde(default)]
    pub access: Vec<Access>,
    /// Questions asked at deploy time. Asked in order; `when` may only refer to earlier ones.
    #[serde(default)]
    pub questions: Vec<Question>,
    /// Dependencies such as databases. The table key is the name used in references: `${db.url}`.
    #[serde(default)]
    pub requires: BTreeMap<String, Requirement>,
    /// Environment variables with default values. Deployers can override any of them.
    #[serde(default)]
    #[schemars(with = "BTreeMap<String, serde_json::Value>")]
    pub env: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub domains: Vec<Domain>,
    /// Files written before the services start.
    #[serde(default)]
    pub mounts: Vec<Mount>,
}

/// Catalog metadata, shared by every kind of listing.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    /// Unique kebab-case id. In the registry it must equal the directory name.
    pub id: String,
    pub name: String,
    /// One line, up to about 120 characters.
    pub tagline: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    /// SPDX license id, e.g. "MIT", "AGPL-3.0-only".
    pub license: String,
    /// https URL of the source code.
    pub source: String,
    #[serde(default)]
    pub homepage: Option<String>,
    /// Paid or proprietary products this is a free alternative to.
    #[serde(default)]
    pub alternative_to: Vec<String>,
    pub charter: Charter,
}

/// The charter claims a listing makes. Checked at review.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Charter {
    pub cost: Cost,
    pub data: DataPosture,
    /// The free version is complete for individuals and small teams; extras (SSO, audit logs, ...)
    /// are sold separately. Shown as an "open core" badge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open_core: bool,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Cost {
    /// Free with no limits beyond what the software itself has.
    Free,
    /// Free for everyone, with the same fair-use limits for everyone (hosted APIs, MCPs).
    FreeFairUse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DataPosture {
    /// Collects nothing.
    NoData,
    /// Collects only after explicit consent; telemetry off by default.
    OptIn,
    /// Collects only what it needs to run, says exactly what, never sells or shares it.
    Disclosed,
    /// Not yet reviewed against the charter (e.g. freshly imported). Shown as "unreviewed".
    Unreviewed,
}

/// One way to get or use a listing.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Access {
    /// Open it in a browser.
    Web {
        url: String,
        /// Who runs it: "opencult" or a provider's name.
        #[serde(default)]
        host: Option<String>,
        /// Link text when "Open <name>" isn't enough (e.g. "Open the iPhone web app").
        #[serde(default)]
        label: Option<String>,
    },
    /// Deploy with Docker Compose, locally or through a provider.
    Compose {
        #[serde(default = "default_compose_file")]
        file: String,
    },
    Brew {
        package: String,
        #[serde(default)]
        cask: bool,
    },
    Winget {
        package: String,
    },
    Flatpak {
        package: String,
    },
    Apt {
        package: String,
    },
    Fdroid {
        package: String,
    },
    /// Direct downloads per platform.
    Download {
        assets: Vec<DownloadAsset>,
    },
    Npx {
        package: String,
    },
    Uvx {
        package: String,
    },
    Cargo {
        package: String,
    },
    /// An MCP server: a local command or a remote URL (exactly one).
    Mcp {
        #[serde(default)]
        command: Option<String>,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        transport: Option<McpTransport>,
    },
    /// An agent skill: a git repository holding a SKILL.md, at its root or in `path`.
    Skill {
        /// https URL of the git repository.
        repo: String,
        /// Folder inside the repository that holds SKILL.md, when it isn't the root.
        #[serde(default)]
        path: Option<String>,
    },
}

fn default_compose_file() -> String {
    "docker-compose.yml".into()
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownloadAsset {
    pub os: Os,
    #[serde(default)]
    pub arch: Option<String>,
    pub url: String,
    /// What the file is, when the file name doesn't say (e.g. "Debian and Ubuntu (.deb)").
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Windows,
    Linux,
    Android,
    Ios,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum McpTransport {
    Stdio,
    Http,
}

/// A typed prompt whose answer feeds env vars and other values.
#[derive(Debug, Clone, Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// snake_case id. Referenced as `${q.<id>}`.
    pub id: String,
    #[serde(rename = "type")]
    pub kind: QuestionKind,
    pub prompt: String,
    #[serde(default)]
    pub help: Option<String>,
    /// The deployer must answer. Ignored when the question has a `default` or is hidden.
    #[serde(default)]
    pub required: bool,
    /// Used when left blank. A literal, a reference like "admin@${q.domain}", or a generator like "${password:20}".
    #[serde(default)]
    #[schemars(with = "Option<serde_json::Value>")]
    pub default: Option<toml::Value>,
    /// Shorthand: put the answer in this env var.
    #[serde(default)]
    pub env: Option<String>,
    /// Choices for type = "select".
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// For toggles: the strings written for [on, off]. Default ["true", "false"].
    #[serde(default)]
    pub values: Option<[String; 2]>,
    /// Show only when this matches earlier answers, e.g. { enable_email = true }.
    #[serde(default)]
    #[schemars(with = "Option<BTreeMap<String, serde_json::Value>>")]
    pub when: Option<toml::Table>,
    /// Value to use when the question is hidden. Without it, a hidden question's env var is left out.
    #[serde(default)]
    #[schemars(with = "Option<serde_json::Value>")]
    pub when_hidden: Option<toml::Value>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum QuestionKind {
    #[default]
    Text,
    Secret,
    Toggle,
    Select,
    Number,
    Domain,
    Url,
    Email,
}

impl QuestionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Secret => "secret",
            Self::Toggle => "toggle",
            Self::Select => "select",
            Self::Number => "number",
            Self::Domain => "domain",
            Self::Url => "url",
            Self::Email => "email",
        }
    }
}

/// A dependency the template needs. The deployer picks how it's satisfied.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub engine: Engine,
    /// Version range, e.g. ">=14".
    #[serde(default)]
    pub version: Option<String>,
    /// What the deployer may choose. Default: both.
    #[serde(default = "default_modes")]
    pub modes: Vec<RequireMode>,
    #[serde(default)]
    pub default: Option<RequireMode>,
    #[serde(default)]
    pub bind: Bind,
    /// Only require this when it matches answers, e.g. { enable_queue = true }.
    #[serde(default)]
    #[schemars(with = "Option<BTreeMap<String, serde_json::Value>>")]
    pub when: Option<toml::Table>,
}

fn default_modes() -> Vec<RequireMode> {
    vec![RequireMode::Provision, RequireMode::Existing]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Postgres,
    Mysql,
    Mariadb,
    Mongodb,
    Redis,
    Sqlite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RequireMode {
    /// Create it: a compose service locally, a managed instance on a provider.
    Provision,
    /// Ask the deployer for a connection URL.
    Existing,
}

/// How a dependency's connection details reach the app.
#[derive(Debug, Clone, Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Bind {
    /// e.g. DATABASE_URL = "${db.url}" or DB_HOST = "${db.host}".
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Domain {
    /// Compose service that receives the traffic.
    pub service: String,
    pub port: u16,
    pub host: String,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    /// Path inside the deployment where the file is written.
    pub path: String,
    pub content: String,
}
