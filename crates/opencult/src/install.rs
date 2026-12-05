//! `opencult install`: get a listing onto this machine with the best method it has here.
//!
//! OpenCult doesn't package anything itself. It picks one of the listing's access methods that works
//! on this OS with tools you already have (Homebrew, winget, Flatpak, npm, uv, Cargo, git), shows the
//! command, and runs it once you say yes. Downloads are saved, never opened.

use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::Args;
use serde_json::{Value, json};

use crate::discover::fail;
use crate::registry::{self, Entry, is_installer, text};

const METHODS: &[&str] = &[
    "brew", "winget", "flatpak", "apt", "npx", "uvx", "cargo", "download", "skill", "mcp",
];

#[derive(Args)]
pub struct InstallArgs {
    /// A listing id, e.g. hushboard
    id: String,
    /// Use this method instead of the best one for this machine
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(METHODS))]
    via: Option<String>,
    /// Don't ask before running the command
    #[arg(long, short)]
    yes: bool,
    /// Show what would happen and do nothing
    #[arg(long)]
    dry_run: bool,
    /// Where downloads are saved [default: ~/Downloads]
    #[arg(long)]
    dir: Option<PathBuf>,
}

enum Step {
    Run(Vec<String>),
    Download {
        url: String,
        to: PathBuf,
    },
    Skill {
        repo: String,
        path: Option<String>,
        dest: PathBuf,
    },
    Print(String),
}

struct Choice {
    method: &'static str,
    step: Step,
}

fn os() -> &'static str {
    std::env::consts::OS
}

/// Methods to try, best first, for this OS.
fn order() -> &'static [&'static str] {
    match os() {
        "macos" => &["brew", "download", "npx", "uvx", "cargo", "skill", "mcp"],
        "windows" => &["winget", "download", "npx", "uvx", "cargo", "skill", "mcp"],
        _ => &[
            "flatpak", "apt", "brew", "download", "npx", "uvx", "cargo", "skill", "mcp",
        ],
    }
}

fn which(tool: &str) -> bool {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            exts.iter()
                .any(|e| dir.join(format!("{tool}{e}")).is_file())
        })
    })
}

fn arch_matches(asset_arch: &str) -> bool {
    let a = asset_arch.to_lowercase();
    if a.is_empty() || a.contains("universal") {
        return true;
    }
    match std::env::consts::ARCH {
        "aarch64" => a.contains("arm64") || a.contains("aarch64"),
        "x86_64" => {
            a.contains("x64") || a.contains("x86_64") || a.contains("amd64") || a.contains("intel")
        }
        other => a.contains(other),
    }
}

fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/')
        .find(|s| !s.is_empty())
        .unwrap_or("download")
        .to_string()
}

fn skill_name(repo: &str, path: Option<&str>) -> String {
    path.unwrap_or(repo)
        .trim_end_matches(".git")
        .rsplit('/')
        .find(|s| !s.is_empty())
        .unwrap_or("skill")
        .to_string()
}

/// Why a method can't be used here, or the step it would take.
fn plan(e: &Entry, method: &'static str, downloads: &Path) -> Result<Step, String> {
    let first = e.access_of(method).next();
    let pkg = first
        .map(|a| text(a, "package").to_string())
        .unwrap_or_default();
    let need = |tool: &str, name: &str| {
        if which(tool) {
            Ok(())
        } else {
            Err(format!("needs {name}, which isn't on your PATH"))
        }
    };
    let missing = format!("{} has no {method} install", e.name);
    let run = |v: &[&str]| Step::Run(v.iter().map(|s| s.to_string()).collect());
    match method {
        "brew" => {
            let a = first.ok_or_else(|| missing.clone())?;
            need("brew", "Homebrew")?;
            Ok(if a.get("cask").and_then(Value::as_bool) == Some(true) {
                run(&["brew", "install", "--cask", &pkg])
            } else {
                run(&["brew", "install", &pkg])
            })
        }
        "winget" => {
            first.ok_or_else(|| missing.clone())?;
            need("winget", "winget")?;
            Ok(run(&["winget", "install", "--exact", "--id", &pkg]))
        }
        "flatpak" => {
            first.ok_or_else(|| missing.clone())?;
            need("flatpak", "Flatpak")?;
            Ok(run(&["flatpak", "install", "flathub", &pkg]))
        }
        "apt" => {
            first.ok_or_else(|| missing.clone())?;
            need("apt", "apt")?;
            Ok(run(&["sudo", "apt", "install", &pkg]))
        }
        "npx" => {
            first.ok_or_else(|| missing.clone())?;
            need("npm", "npm (Node.js)")?;
            Ok(run(&["npm", "install", "--global", &pkg]))
        }
        "uvx" => {
            first.ok_or_else(|| missing.clone())?;
            need("uv", "uv")?;
            Ok(run(&["uv", "tool", "install", &pkg]))
        }
        "cargo" => {
            first.ok_or_else(|| missing.clone())?;
            need("cargo", "Cargo (Rust)")?;
            Ok(run(&["cargo", "install", &pkg]))
        }
        "download" => {
            let assets = e.assets();
            if assets.is_empty() {
                return Err(missing);
            }
            let here: Vec<&Value> = assets
                .into_iter()
                .filter(|a| text(a, "os") == os() && arch_matches(text(a, "arch")))
                .collect();
            // Prefer an installer (an app) over a bare archive when both are offered.
            let pick = here
                .iter()
                .find(|a| is_installer(text(a, "url")))
                .or(here.first());
            let a = pick.ok_or_else(|| {
                format!(
                    "{} has no download for {} {}",
                    e.name,
                    os(),
                    std::env::consts::ARCH
                )
            })?;
            let url = text(a, "url").to_string();
            Ok(Step::Download {
                to: downloads.join(file_name(&url)),
                url,
            })
        }
        "skill" => {
            let a = first.ok_or_else(|| missing.clone())?;
            need("git", "git")?;
            let repo = text(a, "repo").to_string();
            let path = Some(text(a, "path"))
                .filter(|p| !p.is_empty())
                .map(String::from);
            let home = registry::home().ok_or("can't find your home directory")?;
            let dest = home
                .join(".claude")
                .join("skills")
                .join(skill_name(&repo, path.as_deref()));
            Ok(Step::Skill { repo, path, dest })
        }
        "mcp" => {
            let a = first.ok_or_else(|| missing.clone())?;
            let server = if !text(a, "url").is_empty() {
                json!({ "type": "http", "url": text(a, "url") })
            } else {
                let mut parts = text(a, "command").split_whitespace();
                json!({ "command": parts.next().unwrap_or(""), "args": parts.collect::<Vec<_>>() })
            };
            let config = serde_json::to_string_pretty(&json!({ "mcpServers": { &e.id: server } }))
                .expect("config serializes");
            let mut out = format!("Add this to your MCP client's config:\n\n{config}\n");
            if !text(a, "command").is_empty() {
                out += &format!(
                    "\nClaude Code: claude mcp add {} -- {}\n",
                    e.id,
                    text(a, "command")
                );
            }
            Ok(Step::Print(out))
        }
        _ => Err(missing),
    }
}

fn describe(step: &Step) -> String {
    match step {
        Step::Run(argv) => argv.join(" "),
        Step::Download { url, to } => format!("download {url}\n  to {}", to.display()),
        Step::Skill {
            repo,
            path: None,
            dest,
        } => format!("git clone --depth 1 {repo} {}", dest.display()),
        Step::Skill {
            repo,
            path: Some(p),
            dest,
        } => format!(
            "git clone --depth 1 {repo}, then copy {p} to {}",
            dest.display()
        ),
        Step::Print(_) => "print the client config".into(),
    }
}

fn confirm(question: &str) -> Result<bool, String> {
    eprint!("{question} [Y/n] ");
    io::stderr().flush().ok();
    let mut line = String::new();
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    Ok(matches!(
        line.trim().to_lowercase().as_str(),
        "" | "y" | "yes"
    ))
}

pub fn run(args: InstallArgs) -> ExitCode {
    match install(args) {
        Ok(code) => code,
        Err(e) => fail(e),
    }
}

fn install(args: InstallArgs) -> Result<ExitCode, String> {
    let entries = registry::fetch_index()?;
    let e = registry::find(&entries, &args.id)?;
    let downloads = match &args.dir {
        Some(d) => d.clone(),
        None => registry::home()
            .map(|h| h.join("Downloads"))
            .ok_or("can't find your home directory; pass --dir")?,
    };

    let mut reasons = Vec::new();
    let choice = match args.via.as_deref() {
        Some(m) => {
            let m = METHODS
                .iter()
                .find(|x| **x == m)
                .copied()
                .expect("clap checked it");
            Choice {
                method: m,
                step: plan(e, m, &downloads)?,
            }
        }
        None => {
            let mut found = None;
            for m in order() {
                match plan(e, m, &downloads) {
                    Ok(step) => {
                        found = Some(Choice { method: m, step });
                        break;
                    }
                    Err(why)
                        if e.access_of(m).next().is_some()
                            || (*m == "download" && !e.assets().is_empty()) =>
                    {
                        reasons.push(format!("{m}: {why}"))
                    }
                    Err(_) => {}
                }
            }
            match found {
                Some(c) => c,
                None => return Err(nothing_here(e, &reasons)),
            }
        }
    };

    if let Step::Print(text) = &choice.step {
        print!("{text}");
        return Ok(ExitCode::SUCCESS);
    }
    eprintln!(
        "Installing {} with {}:\n  {}",
        e.name,
        choice.method,
        describe(&choice.step)
    );
    if args.dry_run {
        return Ok(ExitCode::SUCCESS);
    }
    if !args.yes {
        if !io::stdin().is_terminal() {
            return Err("pass --yes to install without being asked".into());
        }
        if !confirm("Go ahead?")? {
            return Ok(ExitCode::FAILURE);
        }
    }
    match choice.step {
        Step::Run(argv) => {
            let status = Command::new(&argv[0])
                .args(&argv[1..])
                .status()
                .map_err(|e| format!("{}: {e}", argv[0]))?;
            Ok(if status.success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Step::Download { url, to } => {
            let bytes = registry::get(&url, 4 << 30)?;
            fs::create_dir_all(to.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
            fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
            println!("Saved {}", to.display());
            if is_installer(&url) {
                println!("Open it to finish installing.");
            }
            Ok(ExitCode::SUCCESS)
        }
        Step::Skill { repo, path, dest } => {
            if dest.exists() {
                return Err(format!(
                    "{} already exists; remove it first to reinstall",
                    dest.display()
                ));
            }
            fs::create_dir_all(dest.parent().unwrap_or(Path::new(".")))
                .map_err(|e| e.to_string())?;
            let clone_to = match &path {
                None => dest.clone(),
                Some(_) => {
                    std::env::temp_dir().join(format!("opencult-skill-{}", std::process::id()))
                }
            };
            let ok = Command::new("git")
                .args(["clone", "--depth", "1", &repo])
                .arg(&clone_to)
                .status()
                .map_err(|e| format!("git: {e}"))?
                .success();
            if !ok {
                return Ok(ExitCode::FAILURE);
            }
            if let Some(p) = path {
                copy_dir(&clone_to.join(&p), &dest)?;
                let _ = fs::remove_dir_all(&clone_to);
            }
            println!("Installed to {}", dest.display());
            Ok(ExitCode::SUCCESS)
        }
        Step::Print(_) => unreachable!(),
    }
}

/// Nothing installs here: say what does work for this listing instead.
fn nothing_here(e: &Entry, reasons: &[String]) -> String {
    let mut msg = format!("nothing to install for {} on this machine", e.name);
    for r in reasons {
        msg += &format!("\n  {r}");
    }
    if e.access_of("compose").next().is_some() {
        msg += &format!("\n  It's self-hosted: run `opencult deploy {}`", e.id);
    }
    for a in e.access_of("web") {
        msg += &format!("\n  Use it online: {}", text(a, "url"));
    }
    for a in e.access_of("fdroid") {
        msg += &format!(
            "\n  Android: https://f-droid.org/packages/{}/",
            text(a, "package")
        );
    }
    msg
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_come_from_the_url_path() {
        assert_eq!(
            file_name("https://x.dev/a/Hushboard-1.1.0.dmg?raw=1"),
            "Hushboard-1.1.0.dmg"
        );
        assert_eq!(
            skill_name("https://github.com/a/vibe-to-ship.git", None),
            "vibe-to-ship"
        );
        assert_eq!(
            skill_name("https://github.com/a/skills", Some("packs/ship")),
            "ship"
        );
    }

    #[test]
    fn universal_and_unlabelled_assets_fit_any_arch() {
        assert!(arch_matches(""));
        assert!(arch_matches("universal"));
    }
}
