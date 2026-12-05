//! `opencult export`: turn a listing into what another platform imports.
//!
//!   dokploy   docker-compose.yml + template.toml, and the base64 string Dokploy's "Import" box takes
//!   coolify   docker-compose.yml + .env to paste into a "Docker Compose Empty" resource
//!   compose   docker-compose.yml + .env (+ mounted files), for plain `docker compose up`
//!
//! Answers are resolved here, exactly as `opencult deploy` resolves them, so the output is one
//! ready deployment: generated secrets are real values. Don't publish it as a template.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, ValueEnum};
use serde::Serialize;
use serde_norway::{Mapping, Value};

use crate::deploy::{override_compose, safe_relative};
use crate::discover::fail;
use crate::plan::{self, AnswerArgs};

#[derive(Clone, Copy, PartialEq, ValueEnum)]
pub enum Target {
    Dokploy,
    Coolify,
    Compose,
}

#[derive(Args)]
pub struct ExportArgs {
    /// Where it's going
    #[arg(value_enum)]
    target: Target,
    /// A listing id (fetched from the registry), a manifest file or a listing directory
    #[arg(default_value = ".")]
    manifest: PathBuf,
    #[command(flatten)]
    answer: AnswerArgs,
    /// Directory to write into [default: ./<id>-<target>]
    #[arg(long)]
    out: Option<PathBuf>,
}

pub fn run(args: ExportArgs) -> ExitCode {
    match export(args) {
        Ok(code) => code,
        Err(e) => fail(e),
    }
}

fn export(args: ExportArgs) -> Result<ExitCode, String> {
    let (manifest, manifest_file) = plan::load_manifest(&args.manifest)?;
    let src_dir = manifest_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let id = manifest.listing.id.clone();
    let Some(resolution) = plan::gather(&manifest, &args.answer, None, &BTreeMap::new(), None)?
    else {
        return Ok(ExitCode::FAILURE);
    };
    let p = &resolution.plan;
    let compose_file = p
        .compose
        .clone()
        .ok_or_else(|| format!("`{id}` has no compose access, so there's nothing to export"))?;
    let compose_src = fs::read_to_string(src_dir.join(&compose_file))
        .map_err(|e| format!("{compose_file}: {e}"))?;

    // Dependencies the target provisions become services in the one compose file; no host ports,
    // because Dokploy and Coolify route by domain.
    let (override_yaml, extra_env) = override_compose(p, &BTreeMap::new());
    let mut compose: Value =
        serde_norway::from_str(&compose_src).map_err(|e| format!("{compose_file}: {e}"))?;
    let extra: Value =
        serde_norway::from_str(&override_yaml).expect("generated override is valid YAML");
    merge_compose(&mut compose, extra);
    let mut compose_text = serde_norway::to_string(&compose).map_err(|e| e.to_string())?;

    let env: Vec<(String, String)> = p
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.value.clone()))
        .chain(extra_env)
        .collect();
    let target = match args.target {
        Target::Dokploy => "dokploy",
        Target::Coolify => "coolify",
        Target::Compose => "compose",
    };
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from(format!("{id}-{target}")));
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let write = |name: &str, text: &str| -> Result<(), String> {
        let path = out.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    let dotenv: String = env
        .iter()
        .map(|(k, v)| format!("{k}={}\n", plan::dotenv_value(v)))
        .collect();

    match args.target {
        Target::Dokploy => {
            // Dokploy writes mounts under ../files/ next to the compose file.
            let mut mounts = Vec::new();
            for m in &p.mounts {
                safe_relative(&m.path)?;
                let inner = m.path.strip_prefix("files/").unwrap_or(&m.path);
                compose_text =
                    compose_text.replace(&format!("./{}", m.path), &format!("../files/{inner}"));
                mounts.push(DokployMount {
                    file_path: format!("/{inner}"),
                    content: m.content.clone(),
                });
            }
            let config = DokployTemplate {
                variables: BTreeMap::new(),
                config: DokployConfig {
                    env: env.iter().map(|(k, v)| format!("{k}={v}")).collect(),
                    domains: p
                        .domains
                        .iter()
                        .map(|d| DokployDomain {
                            service_name: d.service.clone(),
                            port: d.port,
                            host: d.host.clone(),
                            path: d.path.clone(),
                        })
                        .collect(),
                    mounts,
                },
            };
            let toml_text = toml::to_string(&config).map_err(|e| e.to_string())?;
            let blob =
                serde_json::json!({ "compose": compose_text, "config": toml_text }).to_string();
            let b64 = opencult_core::generate::base64(blob.as_bytes());
            write("docker-compose.yml", &compose_text)?;
            write("template.toml", &toml_text)?;
            plan::write_private(&out.join("import.txt"), &(b64.clone() + "\n"))?;
            eprintln!("Wrote {} (contains secrets).", out.display());
            eprintln!(
                "In Dokploy: create a Compose service, open Advanced → Import, and paste the contents of import.txt."
            );
        }
        Target::Coolify => {
            write("docker-compose.yml", &compose_text)?;
            plan::write_private(&out.join(".env"), &dotenv)?;
            for m in &p.mounts {
                write(&safe_relative(&m.path)?.to_string_lossy(), &m.content)?;
            }
            eprintln!("Wrote {} (contains secrets).", out.display());
            eprintln!(
                "In Coolify: New resource → Docker Compose Empty, paste docker-compose.yml, then paste .env into Environment Variables (Developer view)."
            );
            for d in &p.domains {
                eprintln!(
                    "  Set {}'s domain to https://{}:{}",
                    d.service, d.host, d.port
                );
            }
            if !p.mounts.is_empty() {
                eprintln!(
                    "  Add each mounted file under Storages: {}",
                    p.mounts
                        .iter()
                        .map(|m| m.path.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        Target::Compose => {
            write(&compose_file, &compose_text)?;
            plan::write_private(&out.join(".env"), &dotenv)?;
            for m in &p.mounts {
                write(&safe_relative(&m.path)?.to_string_lossy(), &m.content)?;
            }
            eprintln!(
                "Wrote {} (contains secrets). Start it with: docker compose --project-directory {} up -d",
                out.display(),
                out.display()
            );
        }
    }
    plan::print_show_once(&resolution);
    Ok(ExitCode::SUCCESS)
}

#[derive(Serialize)]
struct DokployTemplate {
    variables: BTreeMap<String, String>,
    config: DokployConfig,
}

#[derive(Serialize)]
struct DokployConfig {
    env: Vec<String>,
    domains: Vec<DokployDomain>,
    mounts: Vec<DokployMount>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DokployDomain {
    service_name: String,
    port: u16,
    host: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DokployMount {
    file_path: String,
    content: String,
}

fn key(s: &str) -> Value {
    Value::String(s.into())
}

/// Layer `extra` (opencult's generated services) onto a compose file, the way
/// `docker compose -f a -f b` would for the keys it writes.
fn merge_compose(base: &mut Value, extra: Value) {
    let Value::Mapping(extra) = extra else { return };
    let Some(base) = base.as_mapping_mut() else {
        return;
    };
    for (section, value) in extra {
        let Value::Mapping(items) = value else {
            continue;
        };
        let slot = base
            .entry(section)
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        if slot.is_null() {
            *slot = Value::Mapping(Mapping::new());
        }
        let Some(slot) = slot.as_mapping_mut() else {
            continue;
        };
        for (name, def) in items {
            match slot.get_mut(&name) {
                Some(existing) => merge_service(existing, def),
                None => {
                    slot.insert(name, def);
                }
            }
        }
    }
}

fn merge_service(svc: &mut Value, extra: Value) {
    let Value::Mapping(extra) = extra else { return };
    if svc.is_null() {
        *svc = Value::Mapping(Mapping::new());
    }
    let Some(svc) = svc.as_mapping_mut() else {
        return;
    };
    for (k, v) in extra {
        let field = k.as_str().unwrap_or("").to_string();
        match (field.as_str(), svc.get_mut(&k), v) {
            ("depends_on", Some(existing), Value::Mapping(add)) => {
                // A list form ([db]) becomes a map so each entry can carry a condition.
                if let Value::Sequence(names) = existing {
                    let mut m = Mapping::new();
                    for n in names.drain(..) {
                        let mut cond = Mapping::new();
                        cond.insert(key("condition"), key("service_started"));
                        m.insert(n, Value::Mapping(cond));
                    }
                    *existing = Value::Mapping(m);
                }
                if let Some(m) = existing.as_mapping_mut() {
                    for (n, c) in add {
                        m.insert(n, c);
                    }
                }
            }
            (_, Some(Value::Sequence(existing)), Value::Sequence(add)) => existing.extend(add),
            (_, _, v) => {
                svc.insert(k, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_services_depends_on_and_volumes() {
        let mut base: Value = serde_norway::from_str("services:\n  app:\n    image: a\n    depends_on: [cache]\n    volumes: [\"x:/x\"]\n  cache:\n    image: redis\n").unwrap();
        let extra: Value = serde_norway::from_str("services:\n  db:\n    image: postgres\n  app:\n    depends_on:\n      db:\n        condition: service_healthy\n    volumes: [\"db-data:/data\"]\nvolumes:\n  db-data:\n").unwrap();
        merge_compose(&mut base, extra);
        let app = &base["services"]["app"];
        assert_eq!(
            app["depends_on"]["cache"]["condition"],
            key("service_started")
        );
        assert_eq!(app["depends_on"]["db"]["condition"], key("service_healthy"));
        assert_eq!(app["volumes"].as_sequence().unwrap().len(), 2);
        assert_eq!(base["services"]["db"]["image"], key("postgres"));
        assert!(
            base["volumes"]
                .as_mapping()
                .unwrap()
                .contains_key("db-data")
        );
    }
}
