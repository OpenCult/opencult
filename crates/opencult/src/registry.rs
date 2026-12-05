//! The published catalog: index.json, and each listing's files next to it.
//!
//! Layout, relative to the directory holding index.json:
//!   index.json          every listing's metadata, access and file list
//!   <path>/<file>       each listing's files, e.g. umami/opencult.toml, umami/docker-compose.yml
//!
//! Anyone reads it the same way: this CLI, the website, a cloud provider's integration.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

/// Where the official registry publishes its index.
pub const DEFAULT_REGISTRY: &str = "https://opencult.github.io/registry/index.json";
const MAX_INDEX_BYTES: u64 = 64 << 20;
const MAX_FILE_BYTES: u64 = 64 << 20;

static REGISTRY: OnceLock<String> = OnceLock::new();

/// Set once from --registry / OPENCULT_REGISTRY before any command runs.
pub fn set(location: Option<String>) {
    let _ = REGISTRY.set(location.unwrap_or_else(|| DEFAULT_REGISTRY.to_string()));
}

pub fn location() -> &'static str {
    REGISTRY
        .get()
        .map(String::as_str)
        .unwrap_or(DEFAULT_REGISTRY)
}

/// One listing as the index describes it. Read loosely, so a newer index (new access types,
/// new fields) still works with an older CLI.
#[derive(Debug, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub tagline: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    pub license: String,
    pub source: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub alternative_to: Vec<String>,
    #[serde(default)]
    pub charter: Value,
    /// Directory of the listing, relative to the index.
    pub path: String,
    #[serde(default)]
    pub access: Vec<Value>,
    /// Files in the listing directory, relative to it. Older indexes don't have it.
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Deserialize)]
struct Index {
    listings: Vec<Entry>,
}

pub const KINDS: &[&str] = &["online", "mcp", "app", "cli", "skill", "self-host"];
const INSTALLER: &[&str] = &[
    ".dmg",
    ".pkg",
    ".msi",
    ".exe",
    ".appimage",
    ".deb",
    ".rpm",
    ".apk",
    ".flatpakref",
    ".pkg.tar.zst",
];

pub fn is_installer(url: &str) -> bool {
    let u = url.to_lowercase();
    INSTALLER.iter().any(|e| u.ends_with(e))
}

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

impl Entry {
    pub fn data(&self) -> &str {
        match text(&self.charter, "data") {
            "" => "unreviewed",
            d => d,
        }
    }

    pub fn access_of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
        self.access.iter().filter(move |a| text(a, "type") == kind)
    }

    pub fn assets(&self) -> Vec<&Value> {
        self.access_of("download")
            .flat_map(|a| {
                a.get("assets")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
            })
            .collect()
    }

    /// How people get it, derived from access the same way the website does (site/src/lib/kinds.ts).
    pub fn kinds(&self) -> Vec<&'static str> {
        let has = |t: &str| self.access_of(t).next().is_some();
        let urls: Vec<&str> = self.assets().into_iter().map(|a| text(a, "url")).collect();
        let installers = urls.iter().filter(|u| is_installer(u)).count();
        let cask = |want: bool| {
            self.access_of("brew")
                .any(|a| (a.get("cask").and_then(Value::as_bool) == Some(true)) == want)
        };
        let mut k = Vec::new();
        if has("web") || self.access_of("mcp").any(|a| !text(a, "url").is_empty()) {
            k.push("online");
        }
        if has("mcp") || self.categories.iter().any(|c| c == "mcp") {
            k.push("mcp");
        }
        if ["flatpak", "fdroid", "winget", "apt"]
            .iter()
            .any(|t| has(t))
            || cask(true)
            || installers > 0
        {
            k.push("app");
        }
        if ["npx", "uvx", "cargo"].iter().any(|t| has(t)) || cask(false) || urls.len() > installers
        {
            k.push("cli");
        }
        if has("skill") {
            k.push("skill");
        }
        if has("compose") {
            k.push("self-host");
        }
        k
    }
}

pub fn is_remote(loc: &str) -> bool {
    loc.starts_with("https://") || loc.starts_with("http://")
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(concat!("opencult/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// GET a URL into memory, up to `limit` bytes.
pub fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut res = agent().get(url).call().map_err(|e| format!("{url}: {e}"))?;
    res.body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// The index file, local or remote. A local location may be index.json or a directory holding it.
fn index_location() -> String {
    let loc = location();
    if !is_remote(loc) && Path::new(loc).is_dir() {
        return Path::new(loc)
            .join("index.json")
            .to_string_lossy()
            .into_owned();
    }
    loc.to_string()
}

pub fn fetch_index() -> Result<Vec<Entry>, String> {
    let loc = index_location();
    let bytes = if is_remote(&loc) {
        get(&loc, MAX_INDEX_BYTES)?
    } else {
        fs::read(&loc).map_err(|e| format!("{loc}: {e}"))?
    };
    let index: Index = serde_json::from_slice(&bytes)
        .map_err(|e| format!("{loc}: not an OpenCult index ({e})"))?;
    Ok(index.listings)
}

pub fn find<'a>(entries: &'a [Entry], id: &str) -> Result<&'a Entry, String> {
    entries.iter().find(|e| e.id == id).ok_or_else(|| {
        let close: Vec<&str> = entries
            .iter()
            .map(|e| e.id.as_str())
            .filter(|i| i.contains(id) || id.contains(*i))
            .take(5)
            .collect();
        if close.is_empty() {
            format!(
                "no listing `{id}` in {}. Try: opencult search {id}",
                location()
            )
        } else {
            format!("no listing `{id}`. Did you mean: {}?", close.join(", "))
        }
    })
}

/// A listing id rather than a path: lowercase letters, digits and dashes.
pub fn looks_like_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Download a listing's files into the cache and return that directory.
pub fn fetch_listing(id: &str) -> Result<PathBuf, String> {
    let entries = fetch_index()?;
    let entry = find(&entries, id)?;
    let mut files = entry.files.clone();
    if files.is_empty() {
        // An index from before file lists: the manifest and its compose file cover most listings.
        files.push(opencult_core::MANIFEST_FILE.to_string());
        for a in entry.access_of("compose") {
            files.push(
                match text(a, "file") {
                    "" => "docker-compose.yml",
                    f => f,
                }
                .to_string(),
            );
        }
    }
    let dir = cache_dir()?.join("listings").join(&entry.id);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let loc = index_location();
    let base = &loc[..loc.rfind(['/', '\\']).map_or(0, |i| i + 1)];
    eprintln!("Fetching {} from {}", entry.id, location());
    for f in &files {
        let rel = Path::new(f);
        if rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(format!(
                "the index lists an unsafe file path for `{id}`: {f}"
            ));
        }
        let bytes = if is_remote(&loc) {
            get(&format!("{base}{}/{f}", entry.path), MAX_FILE_BYTES)?
        } else {
            let p = Path::new(base).join(&entry.path).join(rel);
            fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?
        };
        let to = dir.join(rel);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok(dir)
}

fn env_dir(k: &str) -> Option<PathBuf> {
    std::env::var_os(k)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn home() -> Option<PathBuf> {
    env_dir("HOME").or_else(|| env_dir("USERPROFILE"))
}

fn cache_dir() -> Result<PathBuf, String> {
    env_dir("XDG_CACHE_HOME")
        .map(|p| p.join("opencult"))
        .or_else(|| env_dir("LOCALAPPDATA").map(|p| p.join("opencult").join("cache")))
        .or_else(|| home().map(|p| p.join(".cache").join("opencult")))
        .ok_or_else(|| "can't find a cache directory: set XDG_CACHE_HOME or HOME".to_string())
}
