//! `opencult import dokploy <blueprint>`: convert a Dokploy template into an OpenCult listing.
//!
//! Dokploy blueprints are `template.toml` + `docker-compose.yml` + `meta.json`. The mapping:
//!   [variables] x = "${domain}"        → a `domain` question, referenced as ${q.x}
//!   [variables] x = "${email}"         → an `email` question
//!   [variables] x = "${username}"      → a `text` question, default "admin"
//!   [variables] x = <anything else>    → an [env] entry, so every use shares one value
//!   helpers (password, base64, hash, uuid, randomPort, timestamp…) → OpenCult generators
//!   [[config.mounts]] filePath = "/a/b" → mounts path "files/a/b"; compose "../files/" → "./files/"
//! Dokploy doesn't record licenses or data practices, so imports are marked unreviewed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Subcommand};
use opencult_core::template;
use serde::Deserialize;
use toml::Value;

#[derive(Args)]
pub struct ImportArgs {
    #[command(subcommand)]
    source: Source,
}

#[derive(Subcommand)]
enum Source {
    /// A Dokploy blueprint directory (template.toml, docker-compose.yml, meta.json)
    Dokploy {
        blueprint: PathBuf,
        /// Directory to write the listing into [default: ./<id>]
        #[arg(long)]
        out: Option<PathBuf>,
        /// SPDX license id (Dokploy templates don't record one)
        #[arg(long)]
        license: Option<String>,
        /// Overwrite an existing listing
        #[arg(long)]
        force: bool,
    },
}

#[derive(Deserialize)]
struct Meta {
    id: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    links: Links,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize, Default)]
struct Links {
    github: Option<String>,
    website: Option<String>,
}

#[derive(Deserialize, Default)]
struct Template {
    #[serde(default)]
    variables: BTreeMap<String, Value>,
    #[serde(default)]
    config: Config,
}

#[derive(Deserialize, Default)]
struct Config {
    #[serde(default)]
    env: EnvSpec,
    #[serde(default)]
    domains: Vec<DokployDomain>,
    #[serde(default)]
    mounts: Vec<DokployMount>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum EnvSpec {
    Table(BTreeMap<String, Value>),
    List(Vec<String>),
}

impl Default for EnvSpec {
    fn default() -> Self {
        EnvSpec::Table(BTreeMap::new())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DokployDomain {
    service_name: String,
    port: u16,
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DokployMount {
    file_path: String,
    content: String,
}

pub fn run(args: ImportArgs) -> ExitCode {
    let Source::Dokploy {
        blueprint,
        out,
        license,
        force,
    } = args.source;
    match import_dokploy(&blueprint, out, license, force) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn import_dokploy(
    dir: &std::path::Path,
    out: Option<PathBuf>,
    license: Option<String>,
    force: bool,
) -> Result<ExitCode, String> {
    let read = |name: &str| {
        fs::read_to_string(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()))
    };
    let meta: Meta =
        serde_json::from_str(&read("meta.json")?).map_err(|e| format!("meta.json: {e}"))?;
    let tpl: Template =
        toml::from_str(&read("template.toml")?).map_err(|e| format!("template.toml: {e}"))?;
    let compose = read("docker-compose.yml")?;

    let converted = convert(&meta, &tpl, license)?;
    let (manifest, diagnostics) = opencult_core::check(&converted.toml);
    let errors: Vec<_> = diagnostics.iter().filter(|d| d.is_error()).collect();
    if manifest.is_none() || !errors.is_empty() {
        eprintln!("{}", converted.toml);
        for d in errors {
            eprintln!("{d}");
        }
        return Err("the converted manifest doesn't validate (printed above)".into());
    }

    let id = manifest.expect("checked").listing.id;
    let out = out.unwrap_or_else(|| PathBuf::from(&id));
    if out.join("opencult.toml").exists() && !force {
        return Err(format!(
            "{} already exists; pass --force to overwrite",
            out.join("opencult.toml").display()
        ));
    }
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    fs::write(out.join("opencult.toml"), &converted.toml).map_err(|e| e.to_string())?;
    fs::write(
        out.join("docker-compose.yml"),
        compose.replace("../files/", "./files/"),
    )
    .map_err(|e| e.to_string())?;
    if let Some(logo) = meta.logo.as_deref().filter(|l| dir.join(l).is_file()) {
        fs::copy(dir.join(logo), out.join(logo)).map_err(|e| e.to_string())?;
    }
    eprintln!("Imported `{id}` into {}", out.display());
    for d in diagnostics.iter().filter(|d| !d.is_error()) {
        eprintln!("  {d}");
    }
    for n in &converted.notes {
        eprintln!("  note: {n}");
    }
    Ok(ExitCode::SUCCESS)
}

struct Converted {
    toml: String,
    notes: Vec<String>,
}

enum VarKind {
    Question {
        id: String,
        kind: &'static str,
        default: Option<&'static str>,
    },
    Env(String),
}

struct Rewriter {
    vars: BTreeMap<String, VarKind>,
    /// Questions created on the fly for bare ${domain}, ${email}, ${username}.
    implicit: BTreeSet<&'static str>,
    notes: BTreeSet<String>,
}

impl Rewriter {
    fn rewrite(&mut self, s: &str) -> String {
        let Ok(found) = template::placeholders(s) else {
            self.notes.insert(format!(
                "left `{s}` unchanged: it isn't a valid template string"
            ));
            return s.to_string();
        };
        let mut out = String::new();
        let mut last = 0;
        for ph in found {
            out.push_str(&s[last..ph.start]);
            last = ph.end;
            out.push_str(&self.placeholder(&ph.inner));
        }
        out.push_str(&s[last..]);
        out
    }

    fn placeholder(&mut self, inner: &str) -> String {
        if let Some(kind) = self.vars.get(inner) {
            return match kind {
                VarKind::Question { id, .. } => format!("${{q.{id}}}"),
                VarKind::Env(name) => format!("${{env.{name}}}"),
            };
        }
        let (name, arg) = match inner.split_once(':') {
            Some((n, a)) => (n, Some(a)),
            None => (inner, None),
        };
        match (name, arg) {
            ("domain", None) => {
                self.implicit.insert("domain");
                "${q.domain}".into()
            }
            ("email", None) => {
                self.implicit.insert("email");
                "${q.email}".into()
            }
            ("username", None) => {
                self.implicit.insert("username");
                "${q.username}".into()
            }
            ("password" | "base64", Some(n)) => format!("${{{name}:{n}}}"),
            ("password", None) => "${password:32}".into(),
            ("base64", None) => "${base64:32}".into(),
            ("hash", n) => format!("${{hex:{}}}", n.unwrap_or("32")),
            ("uuid", None) => "${uuid}".into(),
            ("randomPort", None) => "${port}".into(),
            ("timestamp" | "timestamps" | "timestampms", _) => {
                if arg.is_some() {
                    self.notes.insert(format!("`${{{inner}}}` became ${{timestamp}} (the current time); the fixed date was dropped"));
                }
                "${timestamp}".into()
            }
            ("jwt", _) => {
                self.notes.insert("uses ${jwt:…}, which opencult can't generate yet; deploying will fail until it can".into());
                format!("${{{inner}}}")
            }
            _ => {
                self.notes
                    .insert(format!("unknown helper `${{{inner}}}` left as is"));
                format!("${{{inner}}}")
            }
        }
    }
}

fn convert(meta: &Meta, tpl: &Template, license: Option<String>) -> Result<Converted, String> {
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let env_pairs: Vec<(String, String)> = match &tpl.config.env {
        EnvSpec::Table(t) => t.iter().map(|(k, v)| (k.clone(), text(v))).collect(),
        EnvSpec::List(items) => items
            .iter()
            .filter_map(|i| {
                i.split_once('=')
                    .map(|(k, v)| (k.trim().to_string(), v.to_string()))
            })
            .collect(),
    };

    // Decide what each variable becomes.
    let mut vars = BTreeMap::new();
    let mut taken: BTreeSet<String> = env_pairs.iter().map(|(k, _)| k.clone()).collect();
    for (name, value) in &tpl.variables {
        let value = text(value);
        let kind = match value.trim() {
            "${domain}" => VarKind::Question {
                id: snake(name),
                kind: "domain",
                default: None,
            },
            "${email}" => VarKind::Question {
                id: snake(name),
                kind: "email",
                default: None,
            },
            "${username}" => VarKind::Question {
                id: snake(name),
                kind: "text",
                default: Some("admin"),
            },
            _ => {
                // Reuse the env key that is exactly this variable, so there's one value, not two.
                let exact = env_pairs
                    .iter()
                    .find(|(_, v)| v.trim() == format!("${{{name}}}"))
                    .map(|(k, _)| k.clone());
                VarKind::Env(exact.unwrap_or_else(|| {
                    let mut n = env_name(name);
                    while taken.contains(&n) {
                        n.push_str("_VALUE");
                    }
                    taken.insert(n.clone());
                    n
                }))
            }
        };
        vars.insert(name.clone(), kind);
    }
    let mut rw = Rewriter {
        vars,
        implicit: BTreeSet::new(),
        notes: BTreeSet::new(),
    };

    let mut env: BTreeMap<String, String> = BTreeMap::new();
    for (name, value) in &tpl.variables {
        if let Some(VarKind::Env(key)) = rw.vars.get(name) {
            let key = key.clone();
            env.insert(key, rw.rewrite(&text(value)));
        }
    }
    for (k, v) in &env_pairs {
        let is_var_alias = rw.vars.iter().any(|(n, kind)| {
            matches!(kind, VarKind::Env(e) if e == k) && v.trim() == format!("${{{n}}}")
        });
        if !is_var_alias {
            let value = rw.rewrite(v);
            env.insert(k.clone(), value);
        }
    }
    let domains: Vec<(String, u16, String, Option<String>)> = tpl
        .config
        .domains
        .iter()
        .map(|d| {
            let host = match &d.host {
                Some(h) => rw.rewrite(h),
                None => rw.rewrite("${domain}"),
            };
            (d.service_name.clone(), d.port, host, d.path.clone())
        })
        .collect();
    let mounts: Vec<(String, String)> = tpl
        .config
        .mounts
        .iter()
        .map(|m| {
            (
                format!("files/{}", m.file_path.trim_start_matches('/')),
                rw.rewrite(&m.content),
            )
        })
        .collect();

    // --- emit TOML ---
    let q = |s: &str| Value::String(s.to_string()).to_string();
    let list = |items: &[String]| {
        format!(
            "[{}]",
            items.iter().map(|s| q(s)).collect::<Vec<_>>().join(", ")
        )
    };
    let id = kebab(&meta.id);
    let (tagline, description) = describe(meta.description.as_deref().unwrap_or(&meta.name));
    let source = meta
        .links
        .github
        .clone()
        .or(meta.links.website.clone())
        .unwrap_or_default();

    let mut t = String::new();
    t.push_str(&format!(
        "# Imported from Dokploy (blueprints/{}). Review before listing.\n",
        meta.id
    ));
    t.push_str("schema = \"opencult/v0\"\n\n[listing]\n");
    t.push_str(&format!(
        "id = {}\nname = {}\ntagline = {}\n",
        q(&id),
        q(&meta.name),
        q(&tagline)
    ));
    if let Some(d) = description {
        t.push_str(&format!("description = {}\n", q(&d)));
    }
    t.push_str(&format!("categories = {}\n", list(&meta.tags)));
    t.push_str(&format!(
        "license = {}\n",
        q(license.as_deref().unwrap_or("NOASSERTION"))
    ));
    t.push_str(&format!("source = {}\n", q(&source)));
    if let Some(w) = &meta.links.website {
        t.push_str(&format!("homepage = {}\n", q(w)));
    }
    t.push_str("\n[listing.charter]\ncost = \"free\"\ndata = \"unreviewed\"\n");
    t.push_str("notes = \"Imported from Dokploy; license and data practices not yet reviewed against the charter.\"\n");
    t.push_str("\n[[access]]\ntype = \"compose\"\nfile = \"docker-compose.yml\"\n");

    let mut questions: Vec<(String, &'static str, Option<&'static str>, String)> = Vec::new();
    for (name, kind) in &rw.vars {
        if let VarKind::Question { id, kind, default } = kind {
            questions.push((
                id.clone(),
                kind,
                *default,
                prompt_for(kind, name, &meta.name),
            ));
        }
    }
    for implicit in &rw.implicit {
        let (kind, default) = match *implicit {
            "domain" => ("domain", None),
            "email" => ("email", None),
            _ => ("text", Some("admin")),
        };
        if !questions.iter().any(|(id, ..)| id == implicit) {
            questions.push((
                implicit.to_string(),
                kind,
                default,
                prompt_for(kind, implicit, &meta.name),
            ));
        }
    }
    for (qid, kind, default, prompt) in &questions {
        t.push_str(&format!(
            "\n[[questions]]\nid = {}\ntype = {}\nprompt = {}\n",
            q(qid),
            q(kind),
            q(prompt)
        ));
        match default {
            Some(d) => t.push_str(&format!("default = {}\n", q(d))),
            None => t.push_str("required = true\n"),
        }
    }
    if !env.is_empty() {
        t.push_str("\n[env]\n");
        for (k, v) in &env {
            t.push_str(&format!("{k} = {}\n", q(v)));
        }
    }
    for (service, port, host, path) in &domains {
        t.push_str(&format!(
            "\n[[domains]]\nservice = {}\nport = {port}\nhost = {}\n",
            q(service),
            q(host)
        ));
        if let Some(p) = path {
            t.push_str(&format!("path = {}\n", q(p)));
        }
    }
    for (path, content) in &mounts {
        t.push_str(&format!(
            "\n[[mounts]]\npath = {}\ncontent = {}\n",
            q(path),
            q(content)
        ));
    }
    if source.is_empty() {
        rw.notes
            .insert("meta.json has no GitHub or website link; set listing.source".into());
    }
    Ok(Converted {
        toml: t,
        notes: rw.notes.into_iter().collect(),
    })
}

fn prompt_for(kind: &str, name: &str, app: &str) -> String {
    match kind {
        "domain" => format!("Domain to serve {app} on"),
        "email" => format!("Email for the {app} admin account"),
        _ if name.contains("user") => format!("Username for the {app} admin account"),
        _ => name.replace('_', " "),
    }
}

/// First sentence as the tagline; the rest (minus Dokploy's own boilerplate) as the description.
fn describe(text: &str) -> (String, Option<String>) {
    let sentences: Vec<&str> = text
        .split_inclusive(". ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let keep: Vec<&str> = sentences
        .iter()
        .copied()
        .filter(|s| !s.contains("Dokploy"))
        .collect();
    let tagline = keep
        .first()
        .copied()
        .unwrap_or(text)
        .trim_end_matches('.')
        .trim()
        .to_string();
    let tagline = if tagline.chars().count() > 120 {
        tagline.chars().take(117).collect::<String>() + "…"
    } else {
        tagline
    };
    let rest = keep.iter().skip(1).copied().collect::<Vec<_>>().join(" ");
    (tagline, (!rest.is_empty()).then_some(rest))
}

fn kebab(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn snake(s: &str) -> String {
    let k = kebab(s).replace('-', "_");
    if k.starts_with(|c: char| c.is_ascii_alphabetic()) {
        k
    } else {
        format!("v_{k}")
    }
}

fn env_name(s: &str) -> String {
    let n = snake(s).to_ascii_uppercase();
    if n.starts_with(|c: char| c.is_ascii_uppercase()) {
        n
    } else {
        format!("V_{n}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(meta: &str, tpl: &str) -> Converted {
        convert(
            &serde_json::from_str(meta).unwrap(),
            &toml::from_str(tpl).unwrap(),
            Some("MIT".into()),
        )
        .unwrap()
    }

    const META: &str = r#"{"id":"plausible","name":"Plausible","description":"Plausible is privacy-friendly analytics. It is lightweight. Self-host it on your own server with Dokploy, which deploys it in a few clicks.","links":{"github":"https://github.com/plausible/analytics","website":"https://plausible.io"},"tags":["analytics"]}"#;

    #[test]
    fn converts_variables_env_domains_mounts() {
        let c = run(
            META,
            r#"
[variables]
main_domain = "${domain}"
secret_base = "${base64:64}"
db_password = "${password:32}"

[[config.domains]]
serviceName = "plausible"
port = 8_000
host = "${main_domain}"

[config.env]
BASE_URL = "http://${main_domain}"
SECRET_KEY_BASE = "${secret_base}"
DATABASE_URL = "postgres://u:${db_password}@db/p"

[[config.mounts]]
filePath = "/clickhouse/config.xml"
content = "<x/>"
"#,
        );
        let (m, d) = opencult_core::check(&c.toml);
        let errors: Vec<_> = d.iter().filter(|x| x.is_error()).collect();
        assert!(m.is_some() && errors.is_empty(), "{}\n{errors:#?}", c.toml);
        let m = m.unwrap();
        assert_eq!(m.listing.tagline, "Plausible is privacy-friendly analytics");
        assert_eq!(m.listing.description.as_deref(), Some("It is lightweight."));
        assert_eq!(m.questions[0].id, "main_domain");
        assert_eq!(m.domains[0].host, "${q.main_domain}");
        let env = |k: &str| m.env[k].as_str().unwrap().to_string();
        // SECRET_KEY_BASE was exactly ${secret_base}: it carries the generator itself, no alias.
        assert_eq!(env("SECRET_KEY_BASE"), "${base64:64}");
        assert!(!m.env.contains_key("SECRET_BASE"));
        assert_eq!(env("DB_PASSWORD"), "${password:32}");
        assert_eq!(env("DATABASE_URL"), "postgres://u:${env.DB_PASSWORD}@db/p");
        assert_eq!(env("BASE_URL"), "http://${q.main_domain}");
        assert_eq!(m.mounts[0].path, "files/clickhouse/config.xml");
    }

    #[test]
    fn env_list_and_helpers() {
        let c = run(
            META,
            r#"
[config]
env = ["PORT=${randomPort}", "KEY=${hash:16}", "ADMIN=${email}"]
"#,
        );
        assert!(c.toml.contains("PORT = \"${port}\""), "{}", c.toml);
        assert!(c.toml.contains("KEY = \"${hex:16}\""), "{}", c.toml);
        assert!(c.toml.contains("ADMIN = \"${q.email}\""), "{}", c.toml);
        assert!(c.toml.contains("type = \"email\""), "{}", c.toml);
    }
}
