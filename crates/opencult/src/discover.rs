//! `opencult search` and `opencult info`: browse the published catalog from the terminal.

use std::process::ExitCode;

use clap::Args;
use serde_json::{Value, json};

use crate::registry::{self, Entry, KINDS, text};

#[derive(Args)]
pub struct SearchArgs {
    /// Words to look for in names, taglines, categories and "instead of". Leave out to list everything.
    query: Vec<String>,
    /// Only this kind
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(KINDS))]
    kind: Option<String>,
    /// Only this category, e.g. analytics
    #[arg(long)]
    category: Option<String>,
    /// How many results to show
    #[arg(long, default_value_t = 20)]
    limit: usize,
    /// Print results as JSON
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
pub struct InfoArgs {
    /// A listing id, e.g. umami
    id: String,
    /// Print the full index entry as JSON
    #[arg(long)]
    json: bool,
}

pub fn fail(e: String) -> ExitCode {
    eprintln!("error: {e}");
    ExitCode::FAILURE
}

/// Higher is a better match; None when a word appears nowhere.
fn score(e: &Entry, words: &[String]) -> Option<u32> {
    let id = e.id.to_lowercase();
    let name = e.name.to_lowercase();
    let alt = e.alternative_to.join(" ").to_lowercase();
    let cats = e.categories.join(" ").to_lowercase();
    let kinds = e.kinds().join(" ");
    let tagline = e.tagline.to_lowercase();
    let desc = e.description.as_deref().unwrap_or("").to_lowercase();
    let whole = words.join(" ");
    let mut s = if !whole.is_empty() && (id == whole || name == whole) {
        100
    } else {
        0
    };
    for w in words {
        let mut best = 0;
        for (field, points, prefix_bonus) in [
            (&id, 20, 10),
            (&name, 20, 10),
            (&alt, 12, 0),
            (&cats, 8, 0),
            (&kinds, 6, 0),
            (&tagline, 5, 0),
            (&desc, 1, 0),
        ] {
            if field.contains(w.as_str()) {
                best = best.max(
                    points
                        + if field.starts_with(w.as_str()) {
                            prefix_bonus
                        } else {
                            0
                        },
                );
            }
        }
        if best == 0 {
            return None;
        }
        s += best;
    }
    Some(s)
}

fn summary(e: &Entry) -> Value {
    json!({ "id": e.id, "name": e.name, "tagline": e.tagline, "kinds": e.kinds(), "categories": e.categories, "license": e.license, "data": e.data() })
}

pub fn search(args: SearchArgs) -> ExitCode {
    let entries = match registry::fetch_index() {
        Ok(e) => e,
        Err(e) => return fail(e),
    };
    let words: Vec<String> = args
        .query
        .iter()
        .flat_map(|q| q.split_whitespace())
        .map(str::to_lowercase)
        .collect();
    let mut hits: Vec<(u32, &Entry)> = entries
        .iter()
        .filter(|e| args.kind.as_deref().is_none_or(|k| e.kinds().contains(&k)))
        .filter(|e| {
            args.category
                .as_deref()
                .is_none_or(|c| e.categories.iter().any(|x| x.eq_ignore_ascii_case(c)))
        })
        .filter_map(|e| score(e, &words).map(|s| (s, e)))
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let total = hits.len();
    hits.truncate(args.limit);

    if args.json {
        let out: Vec<Value> = hits.iter().map(|(_, e)| summary(e)).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&out).expect("results serialize")
        );
        return ExitCode::SUCCESS;
    }
    if total == 0 {
        eprintln!("Nothing found. Try fewer words, or browse https://opencult.org");
        return ExitCode::FAILURE;
    }
    let w = hits.iter().map(|(_, e)| e.id.len()).max().unwrap_or(0);
    let kw = hits
        .iter()
        .map(|(_, e)| e.kinds().join(", ").len())
        .max()
        .unwrap_or(0);
    for (_, e) in &hits {
        println!("{:<w$}  {:<kw$}  {}", e.id, e.kinds().join(", "), e.tagline);
    }
    if total > hits.len() {
        eprintln!(
            "\n{} of {total} shown. Add words, or pass --limit {total}.",
            hits.len()
        );
    }
    eprintln!("\nMore about one: opencult info <id>");
    ExitCode::SUCCESS
}

pub fn info(args: InfoArgs) -> ExitCode {
    let entries = match registry::fetch_index() {
        Ok(e) => e,
        Err(e) => return fail(e),
    };
    let e = match registry::find(&entries, &args.id) {
        Ok(e) => e,
        Err(e) => return fail(e),
    };
    if args.json {
        let mut v = json!({
            "id": e.id, "name": e.name, "tagline": e.tagline, "description": e.description, "categories": e.categories,
            "license": e.license, "source": e.source, "homepage": e.homepage, "alternative_to": e.alternative_to,
            "charter": e.charter, "path": e.path, "access": e.access, "files": e.files,
        });
        v["kinds"] = json!(e.kinds());
        println!(
            "{}",
            serde_json::to_string_pretty(&v).expect("entry serializes")
        );
        return ExitCode::SUCCESS;
    }
    println!("{}: {}", e.name, e.tagline);
    if let Some(d) = &e.description {
        println!("\n{d}");
    }
    println!();
    let row = |k: &str, v: &str| println!("  {k:<12}{v}");
    row("Kind", &e.kinds().join(", "));
    row("License", &e.license);
    row("Data", posture(e.data()));
    if !e.categories.is_empty() {
        row("Categories", &e.categories.join(", "));
    }
    if !e.alternative_to.is_empty() {
        row("Instead of", &e.alternative_to.join(", "));
    }
    row("Source", &e.source);
    if let Some(h) = &e.homepage {
        row("Homepage", h);
    }
    row("Page", &format!("https://opencult.org/tools/{}/", e.id));

    let ways: Vec<String> = e.access.iter().flat_map(|a| how(e, a)).collect();
    if !ways.is_empty() {
        println!("\nGet it");
        for w in ways {
            println!("  {w}");
        }
    }
    ExitCode::SUCCESS
}

fn posture(data: &str) -> &str {
    match data {
        "no-data" => "Collects nothing",
        "opt-in" => "Collects only after you agree",
        "disclosed" => "Collects only what it needs, and says what",
        "unreviewed" => "Not reviewed yet",
        other => other,
    }
}

/// One line per way to get it, matching the website's listing page.
fn how(e: &Entry, a: &Value) -> Vec<String> {
    let s = |k: &str| text(a, k);
    let p = s("package");
    let one = |label: &str, rest: String| vec![format!("{label:<11}{rest}")];
    match s("type") {
        "web" => one(
            "Open",
            format!(
                "{}{}",
                s("url"),
                match s("host") {
                    "" | "opencult" => String::new(),
                    h => format!(" (hosted by {h})"),
                }
            ),
        ),
        "compose" => one("Self-host", format!("opencult deploy {}", e.id)),
        "brew" => one(
            "Homebrew",
            format!(
                "brew install {}{p}",
                if a.get("cask").and_then(Value::as_bool) == Some(true) {
                    "--cask "
                } else {
                    ""
                }
            ),
        ),
        "winget" => one("winget", format!("winget install --id {p}")),
        "flatpak" => one("Flatpak", format!("flatpak install flathub {p}")),
        "apt" => one("apt", format!("sudo apt install {p}")),
        "fdroid" => one("F-Droid", format!("https://f-droid.org/packages/{p}/")),
        "npx" => one("npx", format!("npx {p}")),
        "uvx" => one("uv", format!("uvx {p}")),
        "cargo" => one("Cargo", format!("cargo install {p}")),
        "mcp" if !s("url").is_empty() => one("MCP", s("url").to_string()),
        "mcp" => one(
            "MCP",
            format!(
                "{}   (opencult install {} prints the client config)",
                s("command"),
                e.id
            ),
        ),
        "skill" => one("Skill", format!("opencult install {}", e.id)),
        "download" => e
            .assets()
            .into_iter()
            .filter(|x| {
                a.get("assets")
                    .and_then(Value::as_array)
                    .is_some_and(|v| v.contains(x))
            })
            .map(|x| {
                let plat = [text(x, "os"), text(x, "arch")]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("{:<11}{plat:<22}{}", "Download", text(x, "url"))
            })
            .collect(),
        _ => Vec::new(),
    }
}
