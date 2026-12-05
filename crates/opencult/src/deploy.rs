//! `opencult deploy` (local Docker Compose target) and `opencult down`.
//!
//! A deployment directory holds:
//!   <listing files>         copied from the listing (compose file, configs)
//!   .env                    the plan's env, plus dependency passwords (0600)
//!   compose.opencult.yml    dependency services, local ports, depends_on (regenerated each deploy)
//!   .opencult/state.json    answers + generated values, so redeploys are stable (0600)
//!   .opencult/plan.json     the resolved plan, secrets redacted
//!   .opencult/deployment.json  what `down` needs: project name and compose files

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::Args;
use opencult_core::generate::Host;
use opencult_core::manifest::{Engine, Question, QuestionKind, RequireMode};
use opencult_core::resolve::{DeployPlan, PlannedDependency};
use serde::{Deserialize, Serialize};
use toml::Value;

use crate::host::SystemHost;
use crate::plan::{self, AnswerArgs};

const OVERRIDE_FILE: &str = "compose.opencult.yml";
const META_DIR: &str = ".opencult";

#[derive(Args)]
pub struct DeployArgs {
    /// A listing id (fetched from the registry), a manifest file or a listing directory
    #[arg(default_value = ".")]
    manifest: PathBuf,
    #[command(flatten)]
    answer: AnswerArgs,
    /// Where to put the deployment [default: ~/.local/share/opencult/deployments/<id>]
    #[arg(long)]
    dir: Option<PathBuf>,
    /// Write the files (and check them with `docker compose config`) but don't start anything
    #[arg(long)]
    dry_run: bool,
}

#[derive(Args)]
pub struct DownArgs {
    /// A listing id (deployed to the default location) or a deployment directory
    target: String,
    /// Also delete the data volumes. This erases the app's data.
    #[arg(long)]
    volumes: bool,
}

#[derive(Serialize, Deserialize)]
struct Deployment {
    listing: String,
    project: String,
    compose_files: Vec<String>,
    urls: Vec<String>,
}

pub fn run(args: DeployArgs) -> ExitCode {
    report(deploy(args))
}

pub fn run_down(args: DownArgs) -> ExitCode {
    report(down(args))
}

fn report(r: Result<ExitCode, String>) -> ExitCode {
    r.unwrap_or_else(|e| {
        eprintln!("error: {e}");
        ExitCode::FAILURE
    })
}

fn deploy(args: DeployArgs) -> Result<ExitCode, String> {
    let (manifest, manifest_file) = plan::load_manifest(&args.manifest)?;
    let src_dir = manifest_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let id = manifest.listing.id.clone();
    let dir = match &args.dir {
        Some(d) => d.clone(),
        None => deployments_dir()?.join(&id),
    };
    let state_path = dir.join(META_DIR).join("state.json");
    let previous = plan::read_state(&state_path, &manifest)?;

    // Locally the app is reached through a mapped port, so domain questions default to localhost.
    let mut target_defaults: BTreeMap<String, Value> = manifest
        .questions
        .iter()
        .filter(|q| q.kind == QuestionKind::Domain)
        .map(|q| (q.id.clone(), Value::String("localhost".into())))
        .collect();
    // A dry run only checks that the listing resolves to a compose project, so required questions
    // nobody answered get a placeholder of the right type instead of failing. Nothing is started.
    if args.dry_run {
        for q in manifest
            .questions
            .iter()
            .filter(|q| q.required && q.default.is_none())
        {
            target_defaults
                .entry(q.id.clone())
                .or_insert_with(|| dry_run_placeholder(q));
        }
    }
    let Some(resolution) = plan::gather(
        &manifest,
        &args.answer,
        previous.clone(),
        &target_defaults,
        Some("localhost"),
    )?
    else {
        return Ok(ExitCode::FAILURE);
    };
    let p = &resolution.plan;

    let compose_file = p.compose.clone().ok_or_else(|| {
        format!("`{id}` has no compose access, so there's nothing to run locally")
    })?;
    let compose_src = fs::read_to_string(src_dir.join(&compose_file))
        .map_err(|e| format!("{compose_file}: {e}"))?;
    for d in p
        .dependencies
        .iter()
        .filter(|d| d.mode == RequireMode::Provision && d.engine != Engine::Sqlite)
    {
        if defines_service(&compose_src, &d.name) {
            return Err(format!(
                "{compose_file} already defines a `{0}` service, which clashes with [requires.{0}]; rename the requirement",
                d.name
            ));
        }
    }

    // A stable host port per exposed service, kept in state next to core's generated values.
    let mut state = resolution.state.clone();
    let mut host = SystemHost { domain: None };
    let mut ports = BTreeMap::new();
    for d in &p.domains {
        let key = format!("target.local.port.{}.{}", d.service, d.port);
        let port = match previous.as_ref().and_then(|s| s.generated.get(&key)) {
            Some(v) => v
                .parse::<u16>()
                .map_err(|_| format!("bad port `{v}` in state"))?,
            None => host.free_port()?,
        };
        state.generated.insert(key, port.to_string());
        ports.insert((d.service.clone(), d.port), port);
    }

    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if fs::canonicalize(&src_dir).ok() != fs::canonicalize(&dir).ok() {
        copy_listing(&src_dir, &dir)?;
    }
    let (override_yaml, extra_env) = override_compose(p, &ports);
    let mut dotenv = String::from("# Written by opencult. Contains secrets.\n");
    for (k, v) in p
        .env
        .iter()
        .map(|(k, v)| (k, &v.value))
        .chain(extra_env.iter())
    {
        dotenv.push_str(&format!("{k}={}\n", plan::dotenv_value(v)));
    }
    plan::write_private(&dir.join(".env"), &dotenv)?;
    write(&dir.join(OVERRIDE_FILE), &override_yaml)?;
    for m in &p.mounts {
        let path = dir.join(safe_relative(&m.path)?);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        write(&path, &m.content)?;
    }
    // State is saved before anything starts: if the first start fails halfway, a database may
    // already be initialized with these passwords, so they must never be regenerated.
    plan::write_private(
        &state_path,
        &serde_json::to_string_pretty(&state).expect("state serializes"),
    )?;
    write(
        &dir.join(META_DIR).join("plan.json"),
        &serde_json::to_string_pretty(&p.redacted()).expect("plan serializes"),
    )?;
    let deployment = Deployment {
        listing: id.clone(),
        project: format!("opencult-{id}"),
        compose_files: vec![compose_file, OVERRIDE_FILE.into()],
        urls: ports
            .values()
            .map(|port| format!("http://localhost:{port}"))
            .collect(),
    };
    write(
        &dir.join(META_DIR).join("deployment.json"),
        &serde_json::to_string_pretty(&deployment).expect("serializes"),
    )?;
    eprintln!("Wrote {}", dir.display());

    let docker = docker_available();
    let down_hint = if args.dir.is_some() {
        dir.display().to_string()
    } else {
        id.clone()
    };
    if args.dry_run {
        if docker {
            if !compose(&dir, &deployment, &["config", "--quiet"])? {
                return Ok(ExitCode::FAILURE);
            }
            eprintln!("docker compose config: OK");
        }
        eprintln!("Dry run: nothing started. Run the same command without --dry-run to start it.");
        plan::print_show_once(&resolution);
        return Ok(ExitCode::SUCCESS);
    }
    if !docker {
        return Err(
            "Docker with the compose plugin is required: https://docs.docker.com/get-docker/"
                .into(),
        );
    }
    if !compose(&dir, &deployment, &["up", "-d", "--wait"])? {
        eprintln!(
            "\ndocker compose failed. Files and state are kept in {}: fix the problem and rerun.",
            dir.display()
        );
        return Ok(ExitCode::FAILURE);
    }
    eprintln!("\n{id} is running:");
    for url in &deployment.urls {
        eprintln!("  {url}");
    }
    eprintln!("Stop it with: opencult down {down_hint}");
    plan::print_show_once(&resolution);
    Ok(ExitCode::SUCCESS)
}

fn down(args: DownArgs) -> Result<ExitCode, String> {
    let given = PathBuf::from(&args.target);
    let dir = if given.join(META_DIR).is_dir() {
        given
    } else {
        deployments_dir()?.join(&args.target)
    };
    let meta = dir.join(META_DIR).join("deployment.json");
    let text = fs::read_to_string(&meta)
        .map_err(|_| format!("no deployment found at {}", dir.display()))?;
    let deployment: Deployment =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", meta.display()))?;
    if !docker_available() {
        return Err("Docker with the compose plugin is required".into());
    }
    let mut cmd = vec!["down"];
    if args.volumes {
        cmd.push("--volumes");
    }
    if !compose(&dir, &deployment, &cmd)? {
        return Ok(ExitCode::FAILURE);
    }
    if args.volumes {
        eprintln!("Stopped {} and deleted its data.", deployment.listing);
    } else {
        eprintln!(
            "Stopped {}. Its data is kept; deploy again to bring it back, or pass --volumes to delete it.",
            deployment.listing
        );
    }
    Ok(ExitCode::SUCCESS)
}

struct EngineSpec {
    image: String,
    env: Vec<(&'static str, String)>,
    health: String,
    data_path: &'static str,
    command: Option<Vec<String>>,
}

/// The compose service for a dependency the target creates. Passwords stay in .env;
/// the YAML only references them.
fn engine_spec(d: &PlannedDependency, pw: &str) -> EngineSpec {
    let tag = |default: &str| pick_tag(d.version.as_deref(), default);
    match d.engine {
        Engine::Postgres => {
            let t = tag("17");
            // From 18 the official image keeps data under /var/lib/postgresql/<major>, mounted at the parent.
            let major: u32 = t
                .split('.')
                .next()
                .and_then(|m| m.parse().ok())
                .unwrap_or(17);
            EngineSpec {
                image: format!("postgres:{t}-alpine"),
                env: vec![
                    ("POSTGRES_USER", d.user.clone()),
                    ("POSTGRES_PASSWORD", pw.into()),
                    ("POSTGRES_DB", d.database.clone()),
                ],
                health: format!("pg_isready -U {} -d {}", d.user, d.database),
                data_path: if major >= 18 {
                    "/var/lib/postgresql"
                } else {
                    "/var/lib/postgresql/data"
                },
                command: None,
            }
        }
        Engine::Mysql => EngineSpec {
            image: format!("mysql:{}", tag("8.4")),
            env: vec![
                ("MYSQL_DATABASE", d.database.clone()),
                ("MYSQL_USER", d.user.clone()),
                ("MYSQL_PASSWORD", pw.into()),
                ("MYSQL_RANDOM_ROOT_PASSWORD", "yes".into()),
            ],
            health: "mysqladmin ping -h 127.0.0.1 --silent".into(),
            data_path: "/var/lib/mysql",
            command: None,
        },
        Engine::Mariadb => EngineSpec {
            image: format!("mariadb:{}", tag("11")),
            env: vec![
                ("MARIADB_DATABASE", d.database.clone()),
                ("MARIADB_USER", d.user.clone()),
                ("MARIADB_PASSWORD", pw.into()),
                ("MARIADB_RANDOM_ROOT_PASSWORD", "yes".into()),
            ],
            health: "healthcheck.sh --connect --innodb_initialized".into(),
            data_path: "/var/lib/mysql",
            command: None,
        },
        Engine::Mongodb => EngineSpec {
            image: format!("mongo:{}", tag("8")),
            env: vec![
                ("MONGO_INITDB_ROOT_USERNAME", d.user.clone()),
                ("MONGO_INITDB_ROOT_PASSWORD", pw.into()),
                ("MONGO_INITDB_DATABASE", d.database.clone()),
            ],
            health: "mongosh --quiet --eval 'db.adminCommand({ ping: 1 })'".into(),
            data_path: "/data/db",
            command: None,
        },
        Engine::Redis => EngineSpec {
            image: format!("redis:{}-alpine", tag("7")),
            env: vec![("REDIS_PASSWORD", pw.into())],
            // $$ is Compose's escape for a literal $, so the shell inside the container expands it.
            health: "redis-cli -a \"$$REDIS_PASSWORD\" ping | grep -q PONG".into(),
            data_path: "/data",
            command: Some(vec![
                "sh".into(),
                "-c".into(),
                "exec redis-server --requirepass \"$$REDIS_PASSWORD\" --appendonly yes".into(),
            ]),
        },
        Engine::Sqlite => unreachable!("sqlite has no service"),
    }
}

/// Build compose.opencult.yml: dependency services, local port mappings, and depends_on so apps
/// wait for healthy databases. Returns the YAML and the extra .env entries it references.
pub(crate) fn override_compose(
    plan: &DeployPlan,
    ports: &BTreeMap<(String, u16), u16>,
) -> (String, BTreeMap<String, String>) {
    let q = |s: &str| serde_json::to_string(s).expect("string serializes");
    let mut services = String::new();
    let mut volumes = Vec::new();
    let mut env = BTreeMap::new();
    let mut healthy: Vec<&str> = Vec::new();
    let mut shared_volumes = Vec::new();

    for d in plan
        .dependencies
        .iter()
        .filter(|d| d.mode == RequireMode::Provision)
    {
        let volume = format!("{}-data", d.name);
        volumes.push(volume.clone());
        if d.engine == Engine::Sqlite {
            shared_volumes.push(format!("{volume}:/data"));
            continue;
        }
        let pw_var = format!("OPENCULT_{}_PASSWORD", d.name.to_ascii_uppercase());
        env.insert(pw_var.clone(), d.password.clone());
        let spec = engine_spec(d, &format!("${{{pw_var}}}"));
        services.push_str(&format!(
            "  {}:\n    image: {}\n    restart: unless-stopped\n",
            d.name,
            q(&spec.image)
        ));
        if let Some(cmd) = &spec.command {
            let parts: Vec<String> = cmd.iter().map(|c| q(c)).collect();
            services.push_str(&format!("    command: [{}]\n", parts.join(", ")));
        }
        services.push_str("    environment:\n");
        for (k, v) in &spec.env {
            services.push_str(&format!("      {k}: {}\n", q(v)));
        }
        services.push_str(&format!(
            "    healthcheck:\n      test: [\"CMD-SHELL\", {}]\n      interval: 5s\n      timeout: 5s\n      retries: 30\n",
            q(&spec.health)
        ));
        services.push_str(&format!(
            "    volumes:\n      - {}\n",
            q(&format!("{volume}:{}", spec.data_path))
        ));
        healthy.push(&d.name);
    }

    // Every service with a domain needs its dependencies; locally it also gets a mapped port.
    let mut app: BTreeMap<&str, Vec<String>> = plan
        .domains
        .iter()
        .map(|d| (d.service.as_str(), Vec::new()))
        .collect();
    for ((service, port), host_port) in ports {
        app.entry(service)
            .or_default()
            .push(format!("127.0.0.1:{host_port}:{port}"));
    }
    for (service, mappings) in &app {
        if mappings.is_empty() && healthy.is_empty() && shared_volumes.is_empty() {
            continue;
        }
        services.push_str(&format!("  {service}:\n"));
        if !mappings.is_empty() {
            services.push_str("    ports:\n");
            for m in mappings {
                services.push_str(&format!("      - {}\n", q(m)));
            }
        }
        if !healthy.is_empty() {
            services.push_str("    depends_on:\n");
            for h in &healthy {
                services.push_str(&format!("      {h}:\n        condition: service_healthy\n"));
            }
        }
        if !shared_volumes.is_empty() {
            services.push_str("    volumes:\n");
            for v in &shared_volumes {
                services.push_str(&format!("      - {}\n", q(v)));
            }
        }
    }

    let mut out = String::from(
        "# Written by opencult: dependency services and local ports. Regenerated on every deploy.\n",
    );
    if services.is_empty() {
        out.push_str("services: {}\n");
    } else {
        out.push_str("services:\n");
        out.push_str(&services);
    }
    if !volumes.is_empty() {
        out.push_str("volumes:\n");
        for v in &volumes {
            out.push_str(&format!("  {v}:\n"));
        }
    }
    (out, env)
}

/// Pick an image tag from a version constraint like ">=14", "15" or "^8.0".
/// Uses `default` when it satisfies a lower bound; otherwise the version asked for.
fn pick_tag(version: Option<&str>, default: &str) -> String {
    let Some(v) = version.map(str::trim).filter(|v| !v.is_empty()) else {
        return default.into();
    };
    let (op, num) = [">=", "<=", ">", "<", "=", "^", "~"]
        .iter()
        .find_map(|op| v.strip_prefix(op).map(|rest| (*op, rest.trim())))
        .unwrap_or(("", v));
    let n = |s: &str| s.parse::<f64>().ok();
    match (op, n(num), n(default)) {
        (">=", Some(want), Some(def)) if def >= want => default.into(),
        (">", Some(want), Some(def)) if def > want => default.into(),
        ("<", Some(want), Some(def)) if def < want => default.into(),
        ("<=", Some(want), Some(def)) if def <= want => default.into(),
        (">=" | "=" | "^" | "~" | "", _, _) => num.into(),
        _ => default.into(),
    }
}

/// Does the compose file declare a top-level service with this name? A line check rather than
/// a YAML parse: services are keys indented two spaces under `services:`.
fn defines_service(compose: &str, name: &str) -> bool {
    compose.lines().any(|line| {
        let line = line.split(" #").next().unwrap_or(line).trim_end();
        line == format!("  {name}:")
            || line == format!("  \"{name}\":")
            || line == format!("  '{name}':")
    })
}

/// Reject absolute paths and `..` so a manifest can't write outside its deployment.
pub(crate) fn safe_relative(path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    if p.components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        && p.components().next().is_some()
    {
        Ok(p.to_path_buf())
    } else {
        Err(format!(
            "mount path `{path}` must be relative and stay inside the deployment"
        ))
    }
}

fn copy_listing(src: &Path, dst: &Path) -> Result<(), String> {
    const SKIP: &[&str] = &[".opencult", ".env", ".git", "target", "node_modules"];
    let entries = fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        if SKIP.iter().any(|s| name == *s) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
            copy_listing(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
        }
    }
    Ok(())
}

fn write(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(path, contents).map_err(|e| format!("{}: {e}", path.display()))
}

/// `$XDG_DATA_HOME/opencult/deployments`, else `~/.local/share/opencult/deployments`.
fn deployments_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .ok_or("can't find a home directory; pass --dir")?;
    Ok(base.join("opencult").join("deployments"))
}

fn docker_available() -> bool {
    Command::new("docker")
        .args(["compose", "version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn compose(dir: &Path, d: &Deployment, args: &[&str]) -> Result<bool, String> {
    let mut cmd = Command::new("docker");
    cmd.arg("compose").arg("-p").arg(&d.project);
    for f in &d.compose_files {
        cmd.arg("-f").arg(f);
    }
    let status = cmd
        .args(args)
        .current_dir(dir)
        .status()
        .map_err(|e| format!("couldn't run docker: {e}"))?;
    Ok(status.success())
}

/// What a dry run answers for a required question nobody answered.
fn dry_run_placeholder(q: &Question) -> Value {
    match q.kind {
        QuestionKind::Email => Value::String("admin@example.com".into()),
        QuestionKind::Url => Value::String("https://example.com".into()),
        QuestionKind::Domain => Value::String("localhost".into()),
        QuestionKind::Number => Value::Integer(q.min.map_or(1, |m| m.ceil() as i64)),
        QuestionKind::Toggle => Value::Boolean(false),
        QuestionKind::Select => Value::String(q.options.first().cloned().unwrap_or_default()),
        // "1" works where an app expects a string and where it expects a number (a CPU limit, a count).
        QuestionKind::Text | QuestionKind::Secret => Value::String("1".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opencult_core::resolve::{EnvVar, PlannedDomain};

    #[test]
    fn tags_from_constraints() {
        assert_eq!(pick_tag(None, "17"), "17");
        assert_eq!(pick_tag(Some(">=14"), "17"), "17");
        assert_eq!(pick_tag(Some(">=18"), "17"), "18");
        assert_eq!(pick_tag(Some("15"), "17"), "15");
        assert_eq!(pick_tag(Some("^8.0"), "8.4"), "8.0");
        assert_eq!(pick_tag(Some("<18"), "17"), "17");
    }

    #[test]
    fn finds_existing_services() {
        let compose = "services:\n  app:\n    image: x\n  db:  # database\n    image: y\n";
        assert!(defines_service(compose, "db"));
        assert!(defines_service(compose, "app"));
        assert!(!defines_service(compose, "cache"));
    }

    #[test]
    fn mount_paths_stay_inside() {
        assert!(safe_relative("config/app.yml").is_ok());
        assert!(safe_relative("/etc/passwd").is_err());
        assert!(safe_relative("../escape").is_err());
        assert!(safe_relative("").is_err());
    }

    #[test]
    fn override_keeps_passwords_out_of_yaml() {
        let plan = DeployPlan {
            schema: "opencult/plan/v0",
            listing: "umami".into(),
            compose: Some("docker-compose.yml".into()),
            env: BTreeMap::from([(
                "A".to_string(),
                EnvVar {
                    value: "b".into(),
                    secret: false,
                },
            )]),
            dependencies: vec![PlannedDependency {
                name: "db".into(),
                engine: Engine::Postgres,
                version: Some(">=14".into()),
                mode: RequireMode::Provision,
                url: "postgresql://umami:hunter2@db:5432/umami".into(),
                host: "db".into(),
                port: Some(5432),
                user: "umami".into(),
                password: "hunter2".into(),
                database: "umami".into(),
            }],
            domains: vec![PlannedDomain {
                service: "umami".into(),
                port: 3000,
                host: "localhost".into(),
                path: None,
            }],
            mounts: vec![],
        };
        let ports = BTreeMap::from([(("umami".to_string(), 3000), 41234)]);
        let (yaml, env) = override_compose(&plan, &ports);
        assert!(!yaml.contains("hunter2"), "{yaml}");
        assert!(yaml.contains("\"${OPENCULT_DB_PASSWORD}\""), "{yaml}");
        assert!(yaml.contains("image: \"postgres:17-alpine\""), "{yaml}");
        assert!(yaml.contains("\"127.0.0.1:41234:3000\""), "{yaml}");
        assert!(yaml.contains("condition: service_healthy"), "{yaml}");
        assert_eq!(env["OPENCULT_DB_PASSWORD"], "hunter2");
    }
}
