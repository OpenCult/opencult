//! Answer gathering shared by `plan` and `deploy`, and the `opencult plan` command.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, ValueEnum};
use opencult_core::manifest::QuestionKind;
use opencult_core::resolve::{self, Ask, Inputs, Outcome, Resolution, Source, State, Suggestion};
use opencult_core::{Diagnostic, MANIFEST_FILE, Manifest};
use toml::Value;

use crate::host::SystemHost;

/// How answers are supplied. Shared by every command that resolves a manifest.
#[derive(Args)]
pub struct AnswerArgs {
    /// Answer a question, e.g. --set domain=app.example.com or --set db.mode=existing (repeatable)
    #[arg(long = "set", value_name = "ID=VALUE")]
    pub set: Vec<String>,
    /// Read answers from a TOML file
    #[arg(long, value_name = "FILE")]
    pub answers: Option<PathBuf>,
    /// Override an env var, e.g. --env LOG_LEVEL=debug (repeatable)
    #[arg(long = "env", value_name = "NAME=VALUE")]
    pub env_overrides: Vec<String>,
    /// Never prompt: use defaults, fail on missing answers
    #[arg(long, short)]
    pub yes: bool,
    /// Domain the target assigns, used by ${domain}
    #[arg(long)]
    pub domain: Option<String>,
}

#[derive(Args)]
pub struct PlanArgs {
    /// A listing id (fetched from the registry), a manifest file or a listing directory
    #[arg(default_value = ".")]
    manifest: PathBuf,
    #[command(flatten)]
    answer: AnswerArgs,
    /// Read previous answers and generated values from this file, and write the new state back
    #[arg(long, value_name = "FILE")]
    state: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = Format::Json)]
    format: Format,
    /// Print secret values instead of ••••••
    #[arg(long)]
    show_secrets: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Json,
    Env,
}

pub fn run(args: PlanArgs) -> ExitCode {
    match plan(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn plan(args: PlanArgs) -> Result<ExitCode, String> {
    let (manifest, _) = load_manifest(&args.manifest)?;
    let state = match &args.state {
        Some(p) => read_state(p, &manifest)?,
        None => None,
    };
    let Some(resolution) = gather(&manifest, &args.answer, state, &BTreeMap::new(), None)? else {
        return Ok(ExitCode::FAILURE);
    };
    let plan = if args.show_secrets {
        resolution.plan.clone()
    } else {
        resolution.plan.redacted()
    };
    match args.format {
        Format::Json => println!(
            "{}",
            serde_json::to_string_pretty(&plan).expect("plan serializes")
        ),
        Format::Env => {
            for (k, v) in &plan.env {
                println!("{k}={}", dotenv_value(&v.value));
            }
        }
    }
    print_show_once(&resolution);
    if let Some(path) = &args.state {
        write_private(
            path,
            &serde_json::to_string_pretty(&resolution.state).expect("state serializes"),
        )?;
        eprintln!("State saved to {} (contains secrets).", path.display());
    }
    Ok(ExitCode::SUCCESS)
}

/// Resolve the manifest, asking in the terminal when needed. Returns `None` after printing
/// diagnostics if it can't. `target_defaults` rank just below the deployer's own defaults;
/// `default_domain` is used for `${domain}` when --domain isn't given.
pub fn gather(
    manifest: &Manifest,
    args: &AnswerArgs,
    state: Option<State>,
    target_defaults: &BTreeMap<String, Value>,
    default_domain: Option<&str>,
) -> Result<Option<Resolution>, String> {
    let mut inputs = Inputs::default();
    if let Some(path) = &args.answers {
        inputs.answers = read_toml_flat(path)?;
    }
    for s in &args.set {
        let (k, v) = split_kv(s, "--set")?;
        inputs.answers.insert(k, Value::String(v));
    }
    for s in &args.env_overrides {
        let (k, v) = split_kv(s, "--env")?;
        inputs.env_overrides.insert(k, v);
    }
    if let Some(path) = profile_path().filter(|p| p.is_file()) {
        inputs.profile = read_toml_flat(&path)?;
    }
    for (k, v) in target_defaults {
        inputs.profile.entry(k.clone()).or_insert_with(|| v.clone());
    }
    inputs.state = state;
    inputs.interactive = !args.yes && io::stdin().is_terminal() && io::stderr().is_terminal();

    let mut host = SystemHost {
        domain: args.domain.clone().or(default_domain.map(String::from)),
    };
    loop {
        match resolve::resolve(manifest, &inputs, &mut host) {
            Ok(Outcome::Done(r)) => return Ok(Some(*r)),
            Ok(Outcome::Ask(ask)) => {
                let id = ask.question.id.clone();
                match ask_user(&ask)? {
                    Some(answer) => {
                        inputs.use_default.remove(&id);
                        inputs.answers.insert(id, Value::String(answer));
                    }
                    None => {
                        inputs.answers.remove(&id);
                        inputs.use_default.insert(id);
                    }
                }
            }
            Err(diagnostics) => {
                for d in &diagnostics {
                    eprintln!("{d}");
                }
                if !inputs.interactive {
                    eprintln!(
                        "\nAnswer with --set ID=VALUE or --answers FILE, or run in a terminal to be asked."
                    );
                }
                return Ok(None);
            }
        }
    }
}

/// Load and validate a manifest: a file, a directory containing opencult.toml, or a listing id,
/// which is fetched from the registry when no such path exists here.
pub fn load_manifest(path: &Path) -> Result<(Manifest, PathBuf), String> {
    let fetched;
    let path = match path.to_str() {
        Some(s) if !path.exists() && crate::registry::looks_like_id(s) => {
            fetched = crate::registry::fetch_listing(s)?;
            fetched.as_path()
        }
        _ => path,
    };
    let file = if path.is_dir() {
        path.join(MANIFEST_FILE)
    } else {
        path.to_path_buf()
    };
    let src = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (manifest, diagnostics) = opencult_core::check(&src);
    let errors: Vec<&Diagnostic> = diagnostics.iter().filter(|d| d.is_error()).collect();
    match manifest {
        Some(m) if errors.is_empty() => Ok((m, file)),
        _ => {
            for d in errors {
                eprintln!("{d}");
            }
            Err(format!("{} has errors", file.display()))
        }
    }
}

/// Read a state file if it exists, and check it belongs to this listing.
pub fn read_state(path: &Path, manifest: &Manifest) -> Result<Option<State>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let state: State =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if state.listing != manifest.listing.id {
        return Err(format!(
            "{} belongs to `{}`, not `{}`",
            path.display(),
            state.listing,
            manifest.listing.id
        ));
    }
    Ok(Some(state))
}

/// Write a file only the current user can read (it holds secrets).
pub fn write_private(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut text = contents.to_string();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn print_show_once(r: &Resolution) {
    if !r.show_once.is_empty() {
        eprintln!("\nGenerated for you. Save these now:");
        for s in &r.show_once {
            eprintln!("  {} ({}): {}", s.prompt, s.question, s.value);
        }
    }
}

/// A value for a `.env` file that Docker Compose reads back unchanged.
pub fn dotenv_value(v: &str) -> String {
    let safe = !v.is_empty()
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./:@+,".contains(c));
    if safe {
        v.to_string()
    } else if !v.contains('\'') && !v.contains('\n') {
        // Single quotes: taken literally, no interpolation.
        format!("'{v}'")
    } else {
        let escaped = v
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('$', "$$");
        format!("\"{escaped}\"")
    }
}

/// Prompt for one answer. `None` means "left blank: use the suggestion".
fn ask_user(ask: &Ask) -> Result<Option<String>, String> {
    let q = &ask.question;
    eprintln!();
    if let Some(e) = &ask.error {
        eprintln!("  ✗ {e}");
    }
    eprintln!("? {}", q.prompt);
    if let Some(h) = &q.help {
        eprintln!("  {h}");
    }
    if q.kind == QuestionKind::Select {
        for (i, o) in q.options.iter().enumerate() {
            eprintln!("  {}) {o}", i + 1);
        }
    }
    let hint = match &ask.suggestion {
        Suggestion::None if q.kind == QuestionKind::Toggle => "y/n".to_string(),
        Suggestion::None => String::new(),
        Suggestion::Generated => "leave blank to generate one".into(),
        Suggestion::Value { value, from } => {
            let shown = match (q.kind, value) {
                (QuestionKind::Secret, _) => "keep current".to_string(),
                (_, Value::Boolean(true)) => "Y/n".into(),
                (_, Value::Boolean(false)) => "y/N".into(),
                (_, v) => resolve::render(q, v),
            };
            match from {
                Source::Default => shown,
                Source::Previous => format!("{shown}, from last deploy"),
                Source::Profile => format!("{shown}, from your defaults"),
            }
        }
    };
    let label = if hint.is_empty() {
        "> ".to_string()
    } else {
        format!("[{hint}] > ")
    };

    let line = if q.kind == QuestionKind::Secret {
        rpassword::prompt_password(format!("  {label}")).map_err(|e| e.to_string())?
    } else {
        eprint!("  {label}");
        io::stderr().flush().ok();
        let mut s = String::new();
        if io::stdin()
            .lock()
            .read_line(&mut s)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err("cancelled".into());
        }
        s
    };
    let line = line.trim_end_matches(['\n', '\r']);
    let answer = if q.kind == QuestionKind::Secret {
        line.to_string()
    } else {
        line.trim().to_string()
    };
    if answer.is_empty() {
        return Ok(None);
    }
    if q.kind == QuestionKind::Select
        && let Some(opt) = answer
            .parse::<usize>()
            .ok()
            .and_then(|n| q.options.get(n.wrapping_sub(1)))
    {
        return Ok(Some(opt.clone()));
    }
    Ok(Some(answer))
}

fn split_kv(s: &str, flag: &str) -> Result<(String, String), String> {
    s.split_once('=')
        .map(|(k, v)| (k.trim().to_string(), v.to_string()))
        .filter(|(k, _)| !k.is_empty())
        .ok_or(format!("{flag} expects KEY=VALUE, got `{s}`"))
}

/// Read a TOML file into dotted keys, so `[db]\nmode = "existing"` becomes `db.mode`.
fn read_toml_flat(path: &Path) -> Result<BTreeMap<String, Value>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = BTreeMap::new();
    flatten("", table, &mut out);
    Ok(out)
}

fn flatten(prefix: &str, table: toml::Table, out: &mut BTreeMap<String, Value>) {
    for (k, v) in table {
        let key = if prefix.is_empty() {
            k
        } else {
            format!("{prefix}.{k}")
        };
        match v {
            Value::Table(t) => flatten(&key, t, out),
            v => {
                out.insert(key, v);
            }
        }
    }
}

/// `$XDG_CONFIG_HOME/opencult/defaults.toml`, else `~/.config/opencult/defaults.toml`.
fn profile_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("opencult").join("defaults.toml"))
}

#[cfg(test)]
mod tests {
    use super::dotenv_value;

    #[test]
    fn dotenv_quoting() {
        assert_eq!(
            dotenv_value("postgresql://u:p@db:5432/x"),
            "postgresql://u:p@db:5432/x"
        );
        assert_eq!(dotenv_value("has space"), "'has space'");
        assert_eq!(dotenv_value("it's $5"), "\"it's $$5\"");
        assert_eq!(dotenv_value(""), "''");
    }
}
