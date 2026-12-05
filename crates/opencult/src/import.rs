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
use opencult_core::validate::CATEGORIES;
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
    /// Keys of [config.env]: Dokploy values may refer to each other (`${POSTGRES_DB}`).
    env_keys: BTreeSet<String>,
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
        if self.env_keys.contains(inner) {
            return format!("${{env.{inner}}}");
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
            // Dokploy's [variables] become [env] entries with the same names, so SECRET and PAYLOAD still resolve.
            ("jwt", Some(a)) if a.contains(':') => format!("${{{inner}}}"),
            ("jwt", _) => "${hex:64}".into(),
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
    // `KEY = "${KEY}"` is Dokploy's way of saying "the deployer fills this in" (API keys, tokens).
    let provided: Vec<String> = env_pairs
        .iter()
        .filter(|(k, v)| v.trim() == format!("${{{k}}}"))
        .map(|(k, _)| k.clone())
        .collect();
    let mut rw = Rewriter {
        vars,
        implicit: BTreeSet::new(),
        env_keys: env_pairs
            .iter()
            .map(|(k, _)| k.clone())
            .filter(|k| !provided.contains(k))
            .collect(),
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
        if provided.contains(k) {
            env.insert(k.clone(), format!("${{q.{}}}", snake(k)));
        } else if !is_var_alias {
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
    let (tagline, description) = describe(
        meta.description.as_deref().unwrap_or(&meta.name),
        &meta.name,
    );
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
    let categories = categories_for(&meta.tags);
    if categories.is_empty() {
        rw.notes.insert(format!(
            "no Dokploy tag ({}) maps to a known category; add one by hand",
            meta.tags.join(", ")
        ));
    }
    t.push_str(&format!("categories = {}\n", list(&categories)));
    t.push_str(&format!(
        "license = {}\n",
        q(license.as_deref().unwrap_or("NOASSERTION"))
    ));
    t.push_str(&format!("source = {}\n", q(&source)));
    if let Some(w) = &meta.links.website {
        t.push_str(&format!("homepage = {}\n", q(w)));
    }
    t.push_str("\n[listing.charter]\ncost = \"free\"\ndata = \"unreviewed\"\n");
    let notes = match license.as_deref() {
        Some(l) if l != "NOASSERTION" => format!(
            "Imported from Dokploy. License {l} as reported by the GitHub API; cost and data practices not yet reviewed against the charter."
        ),
        _ => "Imported from Dokploy; license and data practices not yet reviewed against the charter.".into(),
    };
    t.push_str(&format!("notes = {}\n", q(&notes)));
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
    for k in &provided {
        if !questions.iter().any(|(id, ..)| *id == snake(k)) {
            questions.push((snake(k), "secret", None, k.clone()));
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

/// Dokploy tags are free text (728 distinct ones across its catalog); categories are a fixed list.
/// Keep tags that already are categories, translate known synonyms, drop the rest, at most 4.
fn categories_for(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.trim().to_lowercase().replace(' ', "-");
        let category = if CATEGORIES.contains(&tag.as_str()) {
            Some(tag.as_str())
        } else {
            TAG_CATEGORIES
                .iter()
                .find(|(t, _)| *t == tag)
                .map(|(_, c)| *c)
        };
        if let Some(c) = category.filter(|c| !out.iter().any(|o| o == c)) {
            out.push(c.to_string());
        }
        if out.len() == 4 {
            break;
        }
    }
    out
}

/// Dokploy tag → OpenCult category, for tags that aren't categories themselves.
/// Generic tags ("self-hosted", "open-source", "simple") are left out on purpose.
const TAG_CATEGORIES: &[(&str, &str)] = &[
    ("llm", "ai"),
    ("agents", "ai"),
    ("agent", "ai"),
    ("chatbot", "ai"),
    ("machine-learning", "ai"),
    ("openai", "ai"),
    ("openai-compatible", "ai"),
    ("ollama", "ai"),
    ("generative-ai", "ai"),
    ("ai-agent", "ai"),
    ("inference", "ai"),
    ("rag", "ai"),
    ("embeddings", "ai"),
    ("text-to-speech", "ai"),
    ("image-generation", "ai"),
    ("text-to-image", "ai"),
    ("video-generation", "ai"),
    ("text-to-video", "ai"),
    ("image-to-video", "ai"),
    ("nlp", "ai"),
    ("artificial-intelligence", "ai"),
    ("transcription", "ai"),
    ("claude", "ai"),
    ("claude-code", "ai"),
    ("codex", "ai"),
    ("copilotkit", "ai"),
    ("ai-integration", "ai"),
    ("graphrag", "ai"),
    ("assistant", "ai"),
    ("byok", "ai"),
    ("ia", "ai"),
    ("voice", "ai"),
    ("webui", "ai"),
    ("product-analytics", "analytics"),
    ("session-replay", "analytics"),
    ("ab-testing", "analytics"),
    ("bi", "analytics"),
    ("statistics", "analytics"),
    ("data-analysis", "analytics"),
    ("visualization", "analytics"),
    ("tracking", "analytics"),
    ("web-analytics", "analytics"),
    ("reporting", "analytics"),
    ("workflow", "automation"),
    ("low-code", "automation"),
    ("no-code", "automation"),
    ("nocode", "automation"),
    ("integration", "automation"),
    ("cron", "automation"),
    ("scheduler", "automation"),
    ("etl", "automation"),
    ("elt", "automation"),
    ("pipeline", "automation"),
    ("pipelines", "automation"),
    ("flows", "automation"),
    ("orchestration", "automation"),
    ("bpmn", "automation"),
    ("webhook", "automation"),
    ("bot", "automation"),
    ("esb", "automation"),
    ("event-driven", "automation"),
    ("data-labeling", "automation"),
    ("annotation", "automation"),
    ("borg", "backup"),
    ("docker-volumes", "backup"),
    ("blog", "blogging"),
    ("publishing", "blogging"),
    ("writing", "blogging"),
    ("articles", "blogging"),
    ("bookmark-manager", "bookmarks"),
    ("read-it-later", "bookmarks"),
    ("link-sharing", "bookmarks"),
    ("links", "bookmarks"),
    ("archiving", "bookmarks"),
    ("archive", "bookmarks"),
    ("scheduling", "calendar"),
    ("booking", "calendar"),
    ("appointments", "calendar"),
    ("caldav", "calendar"),
    ("reservations", "calendar"),
    ("time-blocking", "calendar"),
    ("planner", "calendar"),
    ("carddav", "calendar"),
    ("contacts", "calendar"),
    ("messaging", "chat"),
    ("matrix", "chat"),
    ("whatsapp", "chat"),
    ("voice-chat", "chat"),
    ("telegram", "chat"),
    ("slack", "chat"),
    ("discord", "chat"),
    ("xmpp", "chat"),
    ("team-chat", "chat"),
    ("content-management", "cms"),
    ("headless", "cms"),
    ("website-builder", "cms"),
    ("wordpress", "cms"),
    ("static-site", "cms"),
    ("website", "cms"),
    ("mdx", "cms"),
    ("video-conferencing", "communication"),
    ("meetings", "communication"),
    ("meeting", "communication"),
    ("voip", "communication"),
    ("sip", "communication"),
    ("telephony", "communication"),
    ("pstn", "communication"),
    ("webrtc", "communication"),
    ("sms", "communication"),
    ("notifications", "communication"),
    ("push", "communication"),
    ("ntfy", "communication"),
    ("gotify", "communication"),
    ("apprise", "communication"),
    ("pushover", "communication"),
    ("helpdesk", "communication"),
    ("support", "communication"),
    ("customer-support", "communication"),
    ("customer-service", "communication"),
    ("ticketing", "communication"),
    ("tickets", "communication"),
    ("database", "databases"),
    ("postgres", "databases"),
    ("postgresql", "databases"),
    ("mysql", "databases"),
    ("mariadb", "databases"),
    ("mongodb", "databases"),
    ("redis", "databases"),
    ("sql", "databases"),
    ("sqlite", "databases"),
    ("nosql", "databases"),
    ("graph-database", "databases"),
    ("vector-database", "databases"),
    ("vector-db", "databases"),
    ("time-series", "databases"),
    ("key-value", "databases"),
    ("in-memory", "databases"),
    ("cache", "databases"),
    ("valkey", "databases"),
    ("surrealdb", "databases"),
    ("edgedb", "databases"),
    ("firebird", "databases"),
    ("mssql", "databases"),
    ("timescaledb", "databases"),
    ("pgvector", "databases"),
    ("postgis", "databases"),
    ("olap", "databases"),
    ("dbaas", "databases"),
    ("pgadmin", "databases"),
    ("pooler", "databases"),
    ("supabase", "databases"),
    ("firebase", "databases"),
    ("development", "developer-tools"),
    ("api", "developer-tools"),
    ("devops", "developer-tools"),
    ("docker", "developer-tools"),
    ("ci-cd", "developer-tools"),
    ("ci", "developer-tools"),
    ("ide", "developer-tools"),
    ("coding", "developer-tools"),
    ("code", "developer-tools"),
    ("snippets", "developer-tools"),
    ("testing", "developer-tools"),
    ("backend", "developer-tools"),
    ("framework", "developer-tools"),
    ("nextjs", "developer-tools"),
    ("php", "developer-tools"),
    ("rust", "developer-tools"),
    ("java", "developer-tools"),
    ("python", "developer-tools"),
    ("typescript", "developer-tools"),
    ("go", "developer-tools"),
    ("django", "developer-tools"),
    ("laravel", "developer-tools"),
    ("graphql", "developer-tools"),
    ("postman-alternative", "developer-tools"),
    ("feature-flags", "developer-tools"),
    ("feature-flag", "developer-tools"),
    ("feature-management", "developer-tools"),
    ("feature-toggle", "developer-tools"),
    ("remote-configuration", "developer-tools"),
    ("registry", "developer-tools"),
    ("package-repository", "developer-tools"),
    ("npm", "developer-tools"),
    ("runtime", "developer-tools"),
    ("serverless", "developer-tools"),
    ("containers", "developer-tools"),
    ("container", "developer-tools"),
    ("terminal", "developer-tools"),
    ("ssh", "developer-tools"),
    ("vscode", "developer-tools"),
    ("editor", "developer-tools"),
    ("text-editor", "developer-tools"),
    ("notebook", "developer-tools"),
    ("data-science", "developer-tools"),
    ("pastebin", "developer-tools"),
    ("queue", "developer-tools"),
    ("broker", "developer-tools"),
    ("message-broker", "developer-tools"),
    ("rabbitmq", "developer-tools"),
    ("hosting", "developer-tools"),
    ("server", "developer-tools"),
    ("server-management", "developer-tools"),
    ("panel", "developer-tools"),
    ("console", "developer-tools"),
    ("compose", "developer-tools"),
    ("wakatime", "developer-tools"),
    ("dev-cluster", "developer-tools"),
    ("developer", "developer-tools"),
    ("pdf", "documents"),
    ("document-signing", "documents"),
    ("document-management", "documents"),
    ("document-processing", "documents"),
    ("document-generation", "documents"),
    ("ocr", "documents"),
    ("converter", "documents"),
    ("conversion", "documents"),
    ("document", "documents"),
    ("diagrams", "drawing"),
    ("diagram", "drawing"),
    ("whiteboard", "drawing"),
    ("design", "drawing"),
    ("3d", "drawing"),
    ("animation", "drawing"),
    ("rendering", "drawing"),
    ("prototyping", "drawing"),
    ("ux", "drawing"),
    ("ecommerce", "e-commerce"),
    ("shop", "e-commerce"),
    ("storefront", "e-commerce"),
    ("shopping", "e-commerce"),
    ("pos", "e-commerce"),
    ("retail", "e-commerce"),
    ("smtp", "email"),
    ("webmail", "email"),
    ("mail-server", "email"),
    ("mail", "email"),
    ("imap", "email"),
    ("imap4", "email"),
    ("pop3", "email"),
    ("jmap", "email"),
    ("e-mail", "email"),
    ("temporary-email", "email"),
    ("mailing-list", "email"),
    ("transactional", "email"),
    ("antispam", "email"),
    ("rss", "feeds"),
    ("feed-reader", "feeds"),
    ("news", "feeds"),
    ("news-aggregator", "feeds"),
    ("aggregator", "feeds"),
    ("file-manager", "file-sharing"),
    ("files", "file-sharing"),
    ("file", "file-sharing"),
    ("sharing", "file-sharing"),
    ("sync", "file-sharing"),
    ("file-sync", "file-sharing"),
    ("webdav", "file-sharing"),
    ("upload", "file-sharing"),
    ("torrent", "file-sharing"),
    ("torrents", "file-sharing"),
    ("qbittorrent", "file-sharing"),
    ("deluge", "file-sharing"),
    ("rtorrent", "file-sharing"),
    ("downloader", "file-sharing"),
    ("download", "file-sharing"),
    ("downloads", "file-sharing"),
    ("p2p", "file-sharing"),
    ("peer-to-peer", "file-sharing"),
    ("sftp", "file-sharing"),
    ("directory-listing", "file-sharing"),
    ("text-sharing", "file-sharing"),
    ("budgeting", "finance"),
    ("budget", "finance"),
    ("accounting", "finance"),
    ("bookkeeping", "finance"),
    ("invoicing", "finance"),
    ("invoice", "finance"),
    ("billing", "finance"),
    ("money", "finance"),
    ("money-management", "finance"),
    ("personal-finance", "finance"),
    ("business-finance", "finance"),
    ("expenses", "finance"),
    ("expense-tracking", "finance"),
    ("expense-sharing", "finance"),
    ("group-finances", "finance"),
    ("spending", "finance"),
    ("investing", "finance"),
    ("portfolio", "finance"),
    ("trading", "finance"),
    ("algo-trading", "finance"),
    ("tax", "finance"),
    ("lending", "finance"),
    ("loans", "finance"),
    ("payments", "finance"),
    ("payment", "finance"),
    ("subscription", "finance"),
    ("form", "forms"),
    ("survey", "forms"),
    ("questionnaire", "forms"),
    ("polls", "forms"),
    ("quiz", "forms"),
    ("gaming", "games"),
    ("minecraft", "games"),
    ("game-server", "games"),
    ("multiplayer", "games"),
    ("mmorpg", "games"),
    ("gta", "games"),
    ("pterodactyl", "games"),
    ("git", "git-hosting"),
    ("scm", "git-hosting"),
    ("version-control", "git-hosting"),
    ("gitea", "git-hosting"),
    ("recipes", "food"),
    ("meal-planning", "food"),
    ("grocery", "food"),
    ("groceries", "food"),
    ("pantry", "food"),
    ("shopping-list", "food"),
    ("fitness", "health"),
    ("nutrition", "health"),
    ("habits", "health"),
    ("iot", "home-automation"),
    ("smart-home", "home-automation"),
    ("home", "home-automation"),
    ("home-assistant", "home-automation"),
    ("homekit", "home-automation"),
    ("internet-of-things", "home-automation"),
    ("mqtt", "home-automation"),
    ("lorawan", "home-automation"),
    ("esp32", "home-automation"),
    ("firmware", "home-automation"),
    ("e-ink", "home-automation"),
    ("surveillance", "home-automation"),
    ("camera", "home-automation"),
    ("nvr", "home-automation"),
    ("authentication", "identity"),
    ("auth", "identity"),
    ("authorization", "identity"),
    ("sso", "identity"),
    ("oauth", "identity"),
    ("oauth2", "identity"),
    ("oidc", "identity"),
    ("openid-connect", "identity"),
    ("saml", "identity"),
    ("ldap", "identity"),
    ("iam", "identity"),
    ("identity-management", "identity"),
    ("access-management", "identity"),
    ("2fa", "identity"),
    ("totp", "identity"),
    ("passkeys", "identity"),
    ("role-based-access", "identity"),
    ("documentation", "knowledge-base"),
    ("knowledge-management", "knowledge-base"),
    ("pkm", "knowledge-base"),
    ("knowledge-graph", "knowledge-base"),
    ("q-and-a", "knowledge-base"),
    ("education", "learning"),
    ("lms", "learning"),
    ("courses", "learning"),
    ("e-learning", "learning"),
    ("elearning", "learning"),
    ("language", "learning"),
    ("gps", "maps"),
    ("geospatial", "maps"),
    ("gis", "maps"),
    ("mapping", "maps"),
    ("geolocation", "maps"),
    ("location", "maps"),
    ("routing", "maps"),
    ("travel", "maps"),
    ("streaming", "media"),
    ("media-server", "media"),
    ("media-system", "media"),
    ("jellyfin", "media"),
    ("plex", "media"),
    ("emby", "media"),
    ("kodi", "media"),
    ("movies", "media"),
    ("tv", "media"),
    ("anime", "media"),
    ("subtitles", "media"),
    ("sonarr", "media"),
    ("radarr", "media"),
    ("dvr", "media"),
    ("ebooks", "media"),
    ("books", "media"),
    ("reading", "media"),
    ("comics", "media"),
    ("manga", "media"),
    ("opds", "media"),
    ("audiobooks", "media"),
    ("library", "media"),
    ("movie-tracker", "media"),
    ("trakt", "media"),
    ("observability", "monitoring"),
    ("metrics", "monitoring"),
    ("uptime", "monitoring"),
    ("status-page", "monitoring"),
    ("alerting", "monitoring"),
    ("alerts", "monitoring"),
    ("logging", "monitoring"),
    ("logs", "monitoring"),
    ("prometheus", "monitoring"),
    ("grafana", "monitoring"),
    ("apm", "monitoring"),
    ("opentelemetry", "monitoring"),
    ("traces", "monitoring"),
    ("performance", "monitoring"),
    ("speedtest", "monitoring"),
    ("incident-management", "monitoring"),
    ("on-call", "monitoring"),
    ("error-tracking", "monitoring"),
    ("sentry", "monitoring"),
    ("dashboard", "monitoring"),
    ("audio", "music"),
    ("subsonic", "music"),
    ("playlists", "music"),
    ("radio", "music"),
    ("podcasts", "music"),
    ("podcast", "music"),
    ("lavalink", "music"),
    ("network", "networking"),
    ("vpn", "networking"),
    ("wireguard", "networking"),
    ("proxy", "networking"),
    ("reverse-proxy", "networking"),
    ("gateway", "networking"),
    ("dns", "networking"),
    ("ddns", "networking"),
    ("tunnel", "networking"),
    ("tailscale", "networking"),
    ("firewall", "networking"),
    ("load-balancer", "networking"),
    ("cdn", "networking"),
    ("ssl", "networking"),
    ("certificates", "networking"),
    ("nginx", "networking"),
    ("openresty", "networking"),
    ("ad-blocking", "networking"),
    ("bandwidth", "networking"),
    ("router", "networking"),
    ("tor", "networking"),
    ("webserver", "networking"),
    ("caching", "networking"),
    ("note-taking", "notes"),
    ("markdown", "notes"),
    ("notepad", "notes"),
    ("outliner", "notes"),
    ("journal", "notes"),
    ("obsidian", "notes"),
    ("notion", "notes"),
    ("notion-alternative", "notes"),
    ("spreadsheet", "office"),
    ("document-editor", "office"),
    ("workspace", "office"),
    ("password-manager", "passwords"),
    ("secrets", "passwords"),
    ("password", "passwords"),
    ("secret", "passwords"),
    ("photo", "photos"),
    ("photo-management", "photos"),
    ("image-hosting", "photos"),
    ("gallery", "photos"),
    ("images", "photos"),
    ("private-albums", "photos"),
    ("screenshot", "photos"),
    ("tasks", "productivity"),
    ("todo", "productivity"),
    ("kanban", "productivity"),
    ("task-management", "productivity"),
    ("task-tracking", "productivity"),
    ("pomodoro", "productivity"),
    ("collaboration", "productivity"),
    ("team-collaboration", "productivity"),
    ("remote-work", "productivity"),
    ("utilities", "productivity"),
    ("tools", "productivity"),
    ("utility", "productivity"),
    ("clipboard", "productivity"),
    ("startpage", "productivity"),
    ("launcher", "productivity"),
    ("widgets", "productivity"),
    ("url-shortener", "productivity"),
    ("link-shortener", "productivity"),
    ("shortener", "productivity"),
    ("kanban-board", "project-management"),
    ("issues", "project-management"),
    ("issue-tracking", "project-management"),
    ("agile", "project-management"),
    ("scrum", "project-management"),
    ("roadmap", "project-management"),
    ("projects", "project-management"),
    ("time-tracking", "project-management"),
    ("search-engine", "search"),
    ("metasearch", "search"),
    ("crawler", "search"),
    ("scraping", "search"),
    ("data-extraction", "search"),
    ("website-analyzer", "search"),
    ("privacy", "security"),
    ("encryption", "security"),
    ("antivirus", "security"),
    ("siem", "security"),
    ("pentest", "security"),
    ("bugbounty", "security"),
    ("captcha", "security"),
    ("anti-bot", "security"),
    ("bot-protection", "security"),
    ("compliance", "security"),
    ("xsshunter", "security"),
    ("social-media", "social"),
    ("fediverse", "social"),
    ("activitypub", "social"),
    ("bluesky", "social"),
    ("pds", "social"),
    ("forum", "social"),
    ("community", "social"),
    ("discussion", "social"),
    ("comments", "social"),
    ("i18n", "translation"),
    ("localization", "translation"),
    ("translations", "translation"),
    ("videos", "video"),
    ("rtmp", "video"),
    ("hls", "video"),
    ("srt", "video"),
    ("live-streaming", "video"),
    ("live-video", "video"),
    ("broadcasting", "video"),
    ("ffmpeg", "video"),
    ("youtube-alternative", "video"),
    ("live", "video"),
    ("danmaku", "video"),
    ("youtube", "video"),
    ("object-storage", "storage"),
    ("s3", "storage"),
    ("file-storage", "storage"),
    ("file-system", "storage"),
    ("vdfs", "storage"),
    ("gcs", "storage"),
    ("nas", "storage"),
    ("crm", "business"),
    ("erp", "business"),
    ("inventory", "business"),
    ("hrms", "business"),
    ("hr-management", "business"),
    ("employee-onboarding", "business"),
    ("payroll", "business"),
    ("attendance", "business"),
    ("leaves", "business"),
    ("manufacturing", "business"),
    ("sales", "business"),
    ("client-portal", "business"),
    ("client-management", "business"),
    ("intake", "business"),
    ("asset-management", "business"),
    ("asset-tracking", "business"),
    ("fleet", "business"),
    ("vehicle", "business"),
    ("rental", "business"),
    ("enterprise", "business"),
    ("frappe", "business"),
    ("licensing", "business"),
    ("newsletter", "marketing"),
    ("seo", "marketing"),
    ("campaigns", "marketing"),
    ("cdp", "marketing"),
    ("feedback", "marketing"),
    ("product", "marketing"),
    ("user-research", "marketing"),
];

fn prompt_for(kind: &str, name: &str, app: &str) -> String {
    match kind {
        "domain" => format!("Domain to serve {app} on"),
        "email" => format!("Email for the {app} admin account"),
        _ if name.contains("user") => format!("Username for the {app} admin account"),
        _ => name.replace('_', " "),
    }
}

/// First sentence as the tagline; the rest (minus Dokploy's own boilerplate) as the description.
/// The tagline is tidied to read like a hand-written one: no "Name is a…" opening, no mid-word cut.
fn describe(text: &str, name: &str) -> (String, Option<String>) {
    let text = repair_mojibake(text);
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
    let first = keep
        .first()
        .copied()
        .unwrap_or(&text)
        .trim_end_matches('.')
        .trim();
    let (tagline, cut) = tagline_from(first, name);
    // A shortened tagline loses part of the sentence; keep all of it in the description.
    let rest_from = usize::from(!cut);
    let rest = keep
        .iter()
        .skip(rest_from)
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    (tagline, (!rest.is_empty()).then_some(rest))
}

/// Returns the tagline and whether it had to be shortened.
fn tagline_from(sentence: &str, name: &str) -> (String, bool) {
    let mut t = sentence
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_string();
    let lower = t.to_lowercase();
    for article in ["a ", "an ", "the ", ""] {
        let prefix = format!("{} is {article}", name.to_lowercase());
        if lower.starts_with(&prefix) && t.len() > prefix.len() + 10 {
            t = t[prefix.len()..].to_string();
            let mut chars = t.chars();
            if let Some(c) = chars.next() {
                t = c.to_uppercase().chain(chars).collect();
            }
            break;
        }
    }
    const MAX: usize = 120;
    if t.chars().count() <= MAX {
        return (t, false);
    }
    // Prefer ending at a clause break that leaves a real phrase (30+ characters).
    for seps in [&[": ", "; ", " – ", " — ", " - "][..], &[", "][..]] {
        let at = seps
            .iter()
            .filter_map(|sep| {
                t.match_indices(sep)
                    .map(|(i, _)| i)
                    .find(|&i| (30..=MAX).contains(&t[..i].chars().count()))
            })
            .min();
        if let Some(i) = at {
            return (t[..i].trim_end_matches(['.', ',']).to_string(), true);
        }
    }
    let mut out = String::new();
    for word in t.split(' ') {
        if out.chars().count() + word.chars().count() + 1 > MAX - 1 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    (format!("{}…", out.trim_end_matches([',', ';', ':'])), true)
}

/// Undo UTF-8 text that was decoded as Windows-1252 somewhere upstream ("ðŸ—‚ï¸" → "🗂️").
/// Leaves the text alone unless the repaired bytes are valid UTF-8.
fn repair_mojibake(s: &str) -> String {
    const CP1252: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    if !s.contains(['Ã', 'Â', 'â', 'ð', 'ï']) {
        return s.to_string();
    }
    let bytes: Option<Vec<u8>> = s
        .chars()
        .map(|c| match u32::from(c) {
            n @ 0..=0x7f | n @ 0xa0..=0xff => Some(n as u8),
            _ => CP1252.iter().position(|&x| x == c).map(|i| 0x80 + i as u8),
        })
        .collect();
    bytes
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_else(|| s.to_string())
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
        assert_eq!(m.listing.tagline, "Privacy-friendly analytics");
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
    fn taglines_read_like_hand_written_ones() {
        assert_eq!(
            tagline_from(
                "Ackee is a self-hosted analytics tool for your website",
                "Ackee"
            )
            .0,
            "Self-hosted analytics tool for your website"
        );
        let (t, cut) = tagline_from(
            "2FAuth is a self-hosted web app for managing two-factor authentication tokens: organize all your 2FA accounts, generate codes and keep them safe on your own server",
            "2FAuth",
        );
        assert_eq!(
            t,
            "Self-hosted web app for managing two-factor authentication tokens"
        );
        assert!(cut);
        let (t, _) = tagline_from(&"word ".repeat(40), "X");
        assert!(t.chars().count() <= 120 && t.ends_with("word…"), "{t}");
        // AList's description in Dokploy's meta.json, code point by code point.
        const BROKEN: &str = "\u{f0}\u{178}\u{2014}\u{201a}\u{ef}\u{b8}\u{8f}A file list";
        assert_eq!(repair_mojibake(BROKEN), "\u{1f5c2}\u{fe0f}A file list");
        assert_eq!(
            repair_mojibake("mesh\u{e2}\u{20ac}\u{201d}modeling"),
            "mesh\u{2014}modeling"
        );
        assert_eq!(repair_mojibake("café ünïcode"), "café ünïcode");
        assert_eq!(
            tagline_from(&repair_mojibake(BROKEN), "AList").0,
            "A file list"
        );
    }

    #[test]
    fn tags_become_known_categories() {
        let tags = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            categories_for(&tags(&["self-hosted", "analytics", "privacy"])),
            ["analytics", "security"]
        );
        assert_eq!(
            categories_for(&tags(&["LLM", "Postgres", "ai", "database"])),
            ["ai", "databases"]
        );
        assert_eq!(
            categories_for(&tags(&["rss", "s3", "crm", "wiki", "notes"])).len(),
            4
        );
        assert!(categories_for(&tags(&["self-hosted", "simple"])).is_empty());
        for (_, c) in TAG_CATEGORIES {
            assert!(CATEGORIES.contains(c), "{c} isn't in validate::CATEGORIES");
        }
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

    #[test]
    fn self_references_become_secret_questions() {
        let c = run(
            META,
            "[config]\nenv = [\"GEMINI_API_KEY=${GEMINI_API_KEY}\"]\n",
        );
        let (m, d) = opencult_core::check(&c.toml);
        assert!(
            m.is_some() && !d.iter().any(|x| x.is_error()),
            "{}\n{d:#?}",
            c.toml
        );
        let m = m.unwrap();
        assert_eq!(m.questions[0].id, "gemini_api_key");
        assert_eq!(m.questions[0].kind.as_str(), "secret");
        assert_eq!(
            m.env["GEMINI_API_KEY"].as_str(),
            Some("${q.gemini_api_key}")
        );
    }

    #[test]
    fn env_values_can_refer_to_other_env_keys() {
        let c = run(
            META,
            r#"
[config]
env = ["POSTGRES_DB=app", "DATABASE_URL=postgres://db/${POSTGRES_DB}"]
"#,
        );
        assert!(
            c.toml
                .contains("DATABASE_URL = \"postgres://db/${env.POSTGRES_DB}\""),
            "{}",
            c.toml
        );
    }
}
