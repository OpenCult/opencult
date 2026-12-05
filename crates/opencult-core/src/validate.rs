//! Semantic checks: the rules a JSON Schema can't express.

use std::collections::{BTreeMap, HashMap};

use toml::Value;

use crate::SCHEMA_VERSION;
use crate::condition::Condition;
use crate::diagnostics::Diagnostic;
use crate::manifest::{
    Access, DataPosture, Listing, Manifest, Question, QuestionKind, Requirement,
};
use crate::template::{self, GENERATORS, Ref};

/// Where a string lives, which decides what it may reference.
#[derive(Clone, Copy)]
enum Scope {
    /// Inside questions[i] (default / when_hidden): earlier questions only.
    Question(usize),
    /// An [env] value.
    Env,
    Other,
}

struct Ctx<'a> {
    m: &'a Manifest,
    question_index: HashMap<&'a str, usize>,
}

pub fn validate(m: &Manifest) -> Vec<Diagnostic> {
    let mut d = Vec::new();

    if m.schema != SCHEMA_VERSION {
        d.push(Diagnostic::error(
            "schema",
            format!(
                "unsupported schema `{}`; expected `{SCHEMA_VERSION}`",
                m.schema
            ),
        ));
    }
    check_listing(&m.listing, &mut d);
    if m.access.is_empty() {
        d.push(Diagnostic::error(
            "access",
            "a listing needs at least one [[access]] entry",
        ));
    }
    for (i, a) in m.access.iter().enumerate() {
        check_access(a, &format!("access[{i}]"), &mut d);
    }

    let mut question_index = HashMap::new();
    for (i, q) in m.questions.iter().enumerate() {
        let p = format!("questions[{i}].id");
        if !is_snake_id(&q.id) {
            d.push(Diagnostic::error(&p, format!("`{}` must be snake_case (lowercase letters, digits, `_`, starting with a letter)", q.id)));
        }
        if question_index.insert(q.id.as_str(), i).is_some() {
            d.push(Diagnostic::error(
                &p,
                format!("duplicate question id `{}`", q.id),
            ));
        }
    }
    let ctx = Ctx { m, question_index };

    for (i, q) in m.questions.iter().enumerate() {
        check_question(q, i, &ctx, &mut d);
    }
    for (name, r) in &m.requires {
        check_requirement(name, r, &ctx, &mut d);
    }
    for (k, v) in &m.env {
        let p = format!("env.{k}");
        if !is_env_name(k) {
            d.push(Diagnostic::error(
                &p,
                format!("`{k}` is not a valid env var name (use UPPER_SNAKE_CASE)"),
            ));
        }
        match v {
            Value::String(s) => check_template(s, &p, Scope::Env, &ctx, &mut d),
            Value::Integer(_) | Value::Float(_) | Value::Boolean(_) => {}
            _ => d.push(Diagnostic::error(
                &p,
                "env values must be strings, numbers or booleans",
            )),
        }
    }
    check_env_collisions(m, &mut d);
    for (i, dom) in m.domains.iter().enumerate() {
        let p = format!("domains[{i}]");
        if dom.service.trim().is_empty() {
            d.push(Diagnostic::error(
                format!("{p}.service"),
                "service must not be empty",
            ));
        }
        if dom.port == 0 {
            d.push(Diagnostic::error(
                format!("{p}.port"),
                "port must be between 1 and 65535",
            ));
        }
        check_template(&dom.host, &format!("{p}.host"), Scope::Other, &ctx, &mut d);
    }
    for (i, mount) in m.mounts.iter().enumerate() {
        check_template(
            &mount.content,
            &format!("mounts[{i}].content"),
            Scope::Other,
            &ctx,
            &mut d,
        );
    }
    d
}

fn check_listing(l: &Listing, d: &mut Vec<Diagnostic>) {
    if !is_kebab_id(&l.id) {
        d.push(Diagnostic::error(
            "listing.id",
            format!(
                "`{}` must be kebab-case (lowercase letters, digits, single dashes)",
                l.id
            ),
        ));
    }
    if l.name.trim().is_empty() {
        d.push(Diagnostic::error("listing.name", "name must not be empty"));
    } else if l.name.chars().count() > MAX_NAME {
        d.push(Diagnostic::error(
            "listing.name",
            format!("keep the name under {MAX_NAME} characters; put the rest in the tagline"),
        ));
    }
    if l.description
        .as_ref()
        .is_some_and(|s| s.chars().count() > MAX_DESCRIPTION)
    {
        d.push(Diagnostic::warning(
            "listing.description",
            format!("keep the description under {MAX_DESCRIPTION} characters; link to the project for more"),
        ));
    }
    if l.tagline.trim().is_empty() {
        d.push(Diagnostic::error(
            "listing.tagline",
            "tagline must not be empty",
        ));
    } else if l.tagline.chars().count() > 120 {
        d.push(Diagnostic::warning(
            "listing.tagline",
            "keep the tagline under 120 characters; use `description` for more",
        ));
    }
    if l.license.trim().is_empty() {
        d.push(Diagnostic::error(
            "listing.license",
            "license must be an SPDX id, e.g. \"MIT\"",
        ));
    }
    if !l.source.starts_with("https://") {
        d.push(Diagnostic::error(
            "listing.source",
            "source must be an https:// URL to the source code",
        ));
    }
    if l.license.trim() == "NOASSERTION" {
        d.push(Diagnostic::warning(
            "listing.license",
            "license is unknown (NOASSERTION); set the SPDX id before this is listed",
        ));
    }
    if l.charter.data == DataPosture::Unreviewed {
        d.push(Diagnostic::warning(
            "listing.charter.data",
            "not yet reviewed against the charter; it will be shown as unreviewed",
        ));
    }
    if l.categories.is_empty() {
        d.push(Diagnostic::warning(
            "listing.categories",
            "add at least one category so people can find it",
        ));
    } else if l.categories.len() > MAX_CATEGORIES {
        d.push(Diagnostic::error(
            "listing.categories",
            format!("use at most {MAX_CATEGORIES} categories"),
        ));
    }
    for (i, c) in l.categories.iter().enumerate() {
        let p = format!("listing.categories[{i}]");
        if !is_kebab_id(c) || c.len() > MAX_CATEGORY_LEN {
            d.push(Diagnostic::error(
                p,
                format!("`{c}` must be kebab-case and at most {MAX_CATEGORY_LEN} characters"),
            ));
        } else if !CATEGORIES.contains(&c.as_str()) {
            d.push(Diagnostic::warning(
                p,
                format!("`{c}` isn't a known category; pick one from validate::CATEGORIES or propose adding it"),
            ));
        }
    }
}

const MAX_NAME: usize = 40;
const MAX_DESCRIPTION: usize = 500;
const MAX_CATEGORIES: usize = 4;
const MAX_CATEGORY_LEN: usize = 24;

/// The categories the catalog filters on. A short fixed list keeps the filter usable;
/// unknown categories are a warning so a new area can be proposed in the same pull request.
pub const CATEGORIES: &[&str] = &[
    "ai",
    "analytics",
    "automation",
    "backup",
    "blogging",
    "bookmarks",
    "business",
    "calendar",
    "chat",
    "cms",
    "communication",
    "databases",
    "developer-tools",
    "documents",
    "drawing",
    "e-commerce",
    "email",
    "feeds",
    "file-sharing",
    "finance",
    "food",
    "forms",
    "games",
    "git-hosting",
    "health",
    "home-automation",
    "identity",
    "knowledge-base",
    "learning",
    "maps",
    "marketing",
    "mcp",
    "media",
    "monitoring",
    "music",
    "networking",
    "notes",
    "office",
    "passwords",
    "photos",
    "productivity",
    "project-management",
    "search",
    "security",
    "social",
    "storage",
    "translation",
    "video",
    "wiki",
];

fn check_access(a: &Access, p: &str, d: &mut Vec<Diagnostic>) {
    match a {
        Access::Web { url, label, .. } => {
            if !url.starts_with("https://") {
                d.push(Diagnostic::error(
                    format!("{p}.url"),
                    "url must start with https://",
                ));
            }
            if label
                .as_deref()
                .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 60)
            {
                d.push(Diagnostic::error(
                    format!("{p}.label"),
                    "label must be 1 to 60 characters",
                ));
            }
        }
        Access::Compose { file } => {
            if file.trim().is_empty() {
                d.push(Diagnostic::error(
                    format!("{p}.file"),
                    "file must not be empty",
                ));
            }
        }
        Access::Brew { package, .. }
        | Access::Winget { package }
        | Access::Flatpak { package }
        | Access::Apt { package }
        | Access::Fdroid { package }
        | Access::Npx { package }
        | Access::Uvx { package }
        | Access::Cargo { package } => {
            if package.trim().is_empty() {
                d.push(Diagnostic::error(
                    format!("{p}.package"),
                    "package must not be empty",
                ));
            }
        }
        Access::Download { assets } => {
            if assets.is_empty() {
                d.push(Diagnostic::error(
                    format!("{p}.assets"),
                    "list at least one download",
                ));
            }
            for (i, asset) in assets.iter().enumerate() {
                if !asset.url.starts_with("https://") {
                    d.push(Diagnostic::error(
                        format!("{p}.assets[{i}].url"),
                        "url must start with https://",
                    ));
                }
            }
        }
        Access::Mcp { command, url, .. } => {
            if command.is_some() == url.is_some() {
                d.push(Diagnostic::error(
                    p,
                    "set exactly one of `command` (local server) or `url` (remote server)",
                ));
            }
        }
        Access::Skill { repo, path } => {
            if !repo.starts_with("https://") {
                d.push(Diagnostic::error(
                    format!("{p}.repo"),
                    "repo must start with https://",
                ));
            }
            if path
                .as_deref()
                .is_some_and(|s| s.starts_with('/') || s.split('/').any(|c| c == ".."))
            {
                d.push(Diagnostic::error(
                    format!("{p}.path"),
                    "path must be relative to the repository root",
                ));
            }
        }
    }
}

fn check_question(q: &Question, i: usize, ctx: &Ctx, d: &mut Vec<Diagnostic>) {
    let p = format!("questions[{i}]");
    if q.prompt.trim().is_empty() {
        d.push(Diagnostic::error(
            format!("{p}.prompt"),
            "prompt must not be empty",
        ));
    }
    if let Some(env) = &q.env
        && !is_env_name(env)
    {
        d.push(Diagnostic::error(
            format!("{p}.env"),
            format!("`{env}` is not a valid env var name (use UPPER_SNAKE_CASE)"),
        ));
    }
    if !q.options.is_empty() && q.kind != QuestionKind::Select {
        d.push(Diagnostic::error(
            format!("{p}.options"),
            "`options` only applies to type = \"select\"",
        ));
    }
    if (q.min.is_some() || q.max.is_some()) && q.kind != QuestionKind::Number {
        d.push(Diagnostic::error(
            &p,
            "`min`/`max` only apply to type = \"number\"",
        ));
    }
    if q.values.is_some() && q.kind != QuestionKind::Toggle {
        d.push(Diagnostic::error(
            format!("{p}.values"),
            "`values` only applies to type = \"toggle\"",
        ));
    }
    match q.kind {
        QuestionKind::Select => {
            if q.options.is_empty() {
                d.push(Diagnostic::error(
                    format!("{p}.options"),
                    "a select needs `options`",
                ));
            }
            let mut sorted = q.options.clone();
            sorted.sort();
            if sorted.windows(2).any(|w| w[0] == w[1]) {
                d.push(Diagnostic::error(
                    format!("{p}.options"),
                    "options must be unique",
                ));
            }
        }
        QuestionKind::Number => {
            if let (Some(lo), Some(hi)) = (q.min, q.max)
                && lo > hi
            {
                d.push(Diagnostic::error(&p, "`min` is greater than `max`"));
            }
        }
        _ => {}
    }

    if let Some(v) = &q.default {
        check_answer_value(q, v, &format!("{p}.default"), Scope::Question(i), ctx, d);
        if q.kind == QuestionKind::Secret
            && let Value::String(s) = v
            && !s.contains("${")
        {
            d.push(Diagnostic::warning(
                        format!("{p}.default"),
                        "a fixed default for a secret is the same on every deployment; leave it out or use a generator like `${password:24}`",
                    ));
        }
    }
    if let Some(v) = &q.when_hidden {
        if q.when.is_none() {
            d.push(Diagnostic::warning(
                format!("{p}.when_hidden"),
                "`when_hidden` has no effect without `when`",
            ));
        }
        check_answer_value(
            q,
            v,
            &format!("{p}.when_hidden"),
            Scope::Question(i),
            ctx,
            d,
        );
    }
    if let Some(t) = &q.when {
        check_when(t, &format!("{p}.when"), Some(i), ctx, d);
    }
}

/// Type-check a literal answer value (a default or when_hidden) against the question type.
fn check_answer_value(
    q: &Question,
    v: &Value,
    path: &str,
    scope: Scope,
    ctx: &Ctx,
    d: &mut Vec<Diagnostic>,
) {
    if let Value::String(s) = v
        && s.contains("${")
    {
        // Computed at deploy time; the result is type-checked then.
        check_template(s, path, scope, ctx, d);
        return;
    }
    let kind = q.kind.as_str();
    match q.kind {
        QuestionKind::Toggle if !matches!(v, Value::Boolean(_)) => {
            d.push(Diagnostic::error(
                path,
                "a toggle's value must be true or false",
            ));
        }
        QuestionKind::Number => {
            let n = match v {
                Value::Integer(n) => *n as f64,
                Value::Float(f) => *f,
                _ => {
                    d.push(Diagnostic::error(
                        path,
                        "a number question's value must be a number",
                    ));
                    return;
                }
            };
            if q.min.is_some_and(|lo| n < lo) || q.max.is_some_and(|hi| n > hi) {
                d.push(Diagnostic::error(path, format!("{n} is outside min/max")));
            }
        }
        QuestionKind::Select => match v {
            Value::String(s) if !q.options.contains(s) => {
                d.push(Diagnostic::error(
                    path,
                    format!("`{s}` is not one of the options ({})", q.options.join(", ")),
                ));
            }
            Value::String(_) => {}
            _ => d.push(Diagnostic::error(
                path,
                "a select's value must be one of its options",
            )),
        },
        QuestionKind::Toggle => {}
        _ if !matches!(v, Value::String(_)) => {
            d.push(Diagnostic::error(
                path,
                format!("a {kind} question's value must be a string"),
            ));
        }
        _ => {}
    }
}

/// `before = Some(i)`: the condition belongs to questions[i] and may only read earlier questions.
fn check_when(
    t: &toml::Table,
    path: &str,
    before: Option<usize>,
    ctx: &Ctx,
    d: &mut Vec<Diagnostic>,
) {
    let c = match Condition::parse(t) {
        Ok(c) => c,
        Err(e) => {
            d.push(Diagnostic::error(path, e));
            return;
        }
    };
    for (key, expect) in c.comparisons() {
        let Some(&j) = ctx.question_index.get(key) else {
            d.push(Diagnostic::error(
                path,
                format!("no question with id `{key}`"),
            ));
            continue;
        };
        if before.is_some_and(|i| j >= i) {
            d.push(Diagnostic::error(
                path,
                format!(
                    "`when` can only refer to questions declared earlier; `{key}` is questions[{j}]"
                ),
            ));
            continue;
        }
        let target = &ctx.m.questions[j];
        for v in expect.values() {
            if let Some(msg) = incompatible(target, v) {
                d.push(Diagnostic::error(path, format!("`{key}` {msg}")));
            }
        }
    }
}

fn incompatible(target: &Question, v: &Value) -> Option<String> {
    match (target.kind, v) {
        (QuestionKind::Toggle, Value::Boolean(_)) => None,
        (QuestionKind::Toggle, _) => Some("is a toggle; compare it with true or false".into()),
        (QuestionKind::Select, Value::String(s)) if target.options.contains(s) => None,
        (QuestionKind::Select, Value::String(s)) => Some(format!(
            "is a select and `{s}` is not one of its options ({})",
            target.options.join(", ")
        )),
        (QuestionKind::Select, _) => Some("is a select; compare it with one of its options".into()),
        (QuestionKind::Number, Value::Integer(_) | Value::Float(_)) => None,
        (QuestionKind::Number, _) => Some("is a number; compare it with a number".into()),
        (_, Value::String(_)) => None,
        (k, _) => Some(format!(
            "is a {} question; compare it with a string",
            k.as_str()
        )),
    }
}

fn check_template(s: &str, path: &str, scope: Scope, ctx: &Ctx, d: &mut Vec<Diagnostic>) {
    let found = match template::placeholders(s) {
        Ok(p) => p,
        Err(e) => {
            d.push(Diagnostic::error(path, e));
            return;
        }
    };
    let whole = found.len() == 1 && found[0].start == 0 && found[0].end == s.len();
    for ph in &found {
        match template::parse_ref(&ph.inner) {
            Err(e) => d.push(Diagnostic::error(path, e)),
            Ok(Ref::Generator(_)) => {}
            Ok(Ref::DokployAlias { name, use_instead }) => {
                d.push(Diagnostic::warning(
                    path,
                    format!("`${{{name}}}` is a Dokploy helper; use {use_instead} instead"),
                ));
            }
            Ok(Ref::Env(k)) => {
                if !ctx.m.env.contains_key(&k) {
                    d.push(Diagnostic::error(
                        path,
                        format!("`${{env.{k}}}`: no `{k}` in [env]"),
                    ));
                }
            }
            Ok(Ref::Dependency { name, .. }) => {
                if !ctx.m.requires.contains_key(&name) {
                    let hint = if GENERATORS.contains(&name.as_str()) {
                        " (generators use `:`, e.g. `hex:32`)"
                    } else {
                        ""
                    };
                    d.push(Diagnostic::error(
                        path,
                        format!("`${{{}}}`: no [requires.{name}]{hint}", ph.inner),
                    ));
                }
            }
            Ok(Ref::Question(id)) => {
                let Some(&j) = ctx.question_index.get(id.as_str()) else {
                    d.push(Diagnostic::error(
                        path,
                        format!("`${{q.{id}}}`: no question with id `{id}`"),
                    ));
                    continue;
                };
                if let Scope::Question(i) = scope
                    && j >= i
                {
                    d.push(Diagnostic::error(
                        path,
                        format!(
                            "`${{q.{id}}}`: a question can only use answers to earlier questions"
                        ),
                    ));
                    continue;
                }
                if let Some(target_when) = &ctx.m.questions[j].when {
                    let allowed = match scope {
                        Scope::Env => whole,
                        Scope::Question(i) => ctx.m.questions[i].when.as_ref() == Some(target_when),
                        Scope::Other => false,
                    };
                    if !allowed {
                        d.push(Diagnostic::error(
                            path,
                            format!("`${{q.{id}}}` may be hidden (it has `when`); only a whole [env] value, or a question with the same `when`, can use it"),
                        ));
                    }
                }
            }
        }
    }
}

fn check_requirement(name: &str, r: &Requirement, ctx: &Ctx, d: &mut Vec<Diagnostic>) {
    let p = format!("requires.{name}");
    if !is_snake_id(name) {
        d.push(Diagnostic::error(
            &p,
            format!("`{name}` must be snake_case; it's used in references like `${{{name}.url}}`"),
        ));
    }
    if name == "q" || name == "env" || GENERATORS.contains(&name) {
        d.push(Diagnostic::error(
            &p,
            format!("`{name}` is reserved; pick another name, e.g. `db`"),
        ));
    }
    if r.modes.is_empty() {
        d.push(Diagnostic::error(
            format!("{p}.modes"),
            "allow at least one mode: \"provision\" or \"existing\"",
        ));
    }
    if r.modes.len() == 2 && r.modes[0] == r.modes[1] {
        d.push(Diagnostic::error(
            format!("{p}.modes"),
            "modes must be unique",
        ));
    }
    if let Some(def) = r.default
        && !r.modes.contains(&def)
    {
        d.push(Diagnostic::error(
            format!("{p}.default"),
            "default must be one of `modes`",
        ));
    }
    if r.bind.env.is_empty() {
        d.push(Diagnostic::warning(
            format!("{p}.bind"),
            format!("binds nothing, so the app won't get connection details; add env.DATABASE_URL = \"${{{name}.url}}\""),
        ));
    }
    for (k, v) in &r.bind.env {
        let bp = format!("{p}.bind.env.{k}");
        if !is_env_name(k) {
            d.push(Diagnostic::error(
                &bp,
                format!("`{k}` is not a valid env var name (use UPPER_SNAKE_CASE)"),
            ));
        }
        check_template(v, &bp, Scope::Other, ctx, d);
        if !v.contains(&format!("${{{name}.")) {
            d.push(Diagnostic::warning(
                &bp,
                format!("doesn't use `{name}`; did you mean `${{{name}.url}}`?"),
            ));
        }
    }
    if let Some(t) = &r.when {
        check_when(t, &format!("{p}.when"), None, ctx, d);
    }
}

/// The same env var set in two places is ambiguous: which one wins?
fn check_env_collisions(m: &Manifest, d: &mut Vec<Diagnostic>) {
    let mut owners: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for k in m.env.keys() {
        owners.entry(k).or_default().push("[env]".into());
    }
    for (i, q) in m.questions.iter().enumerate() {
        if let Some(e) = &q.env {
            owners
                .entry(e)
                .or_default()
                .push(format!("questions[{i}] ({})", q.id));
        }
    }
    for (n, r) in &m.requires {
        for k in r.bind.env.keys() {
            owners
                .entry(k)
                .or_default()
                .push(format!("requires.{n}.bind"));
        }
    }
    for (k, places) in owners {
        if places.len() > 1 {
            d.push(Diagnostic::error(
                format!("env.{k}"),
                format!("`{k}` is set in more than one place: {}", places.join(", ")),
            ));
        }
    }
}

fn is_snake_id(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some('a'..='z'))
        && c.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

fn is_kebab_id(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn is_env_name(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some('A'..='Z' | '_'))
        && c.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
}

#[cfg(test)]
mod tests {

    const BASE: &str = r#"
schema = "opencult/v0"

[listing]
id = "t"
name = "T"
tagline = "t"
license = "MIT"
source = "https://example.com"
categories = ["x"]

[listing.charter]
cost = "free"
data = "no-data"

[[access]]
type = "compose"
"#;

    fn errors(extra: &str) -> Vec<String> {
        let (m, d) = crate::check(&format!("{BASE}{extra}"));
        assert!(m.is_some(), "didn't parse: {d:?}");
        d.into_iter()
            .filter(|x| x.is_error())
            .map(|x| x.to_string())
            .collect()
    }

    fn has(errs: &[String], needle: &str) -> bool {
        errs.iter().any(|e| e.contains(needle))
    }

    #[test]
    fn base_is_valid() {
        assert!(errors("").is_empty());
    }

    #[test]
    fn categories_are_bounded() {
        let base = BASE.replace(
            r#"categories = ["x"]"#,
            r#"categories = ["a", "b", "c", "d", "e"]"#,
        );
        let (_, d) = crate::check(&base);
        assert!(
            d.iter()
                .any(|x| x.is_error() && x.to_string().contains("at most 4")),
            "{d:?}"
        );

        let base = BASE.replace(r#"categories = ["x"]"#, r#"categories = ["Self Hosted"]"#);
        let (_, d) = crate::check(&base);
        assert!(
            d.iter()
                .any(|x| x.is_error() && x.to_string().contains("kebab-case")),
            "{d:?}"
        );

        let base = BASE.replace(r#"categories = ["x"]"#, r#"categories = ["analytics"]"#);
        let (_, d) = crate::check(&base);
        assert!(
            !d.iter().any(|x| x.to_string().contains("category")),
            "{d:?}"
        );
    }

    #[test]
    fn long_names_are_rejected() {
        let base = BASE.replace(r#"name = "T""#, &format!(r#"name = "{}""#, "N".repeat(41)));
        let (_, d) = crate::check(&base);
        assert!(
            d.iter()
                .any(|x| x.is_error() && x.to_string().contains("under 40")),
            "{d:?}"
        );
    }

    #[test]
    fn web_labels_are_short() {
        let ok = "\n[[access]]\ntype = \"web\"\nurl = \"https://a.example\"\nlabel = \"Open the iPhone web app\"\n";
        assert!(errors(ok).is_empty(), "{:?}", errors(ok));
        let long = format!(
            "\n[[access]]\ntype = \"web\"\nurl = \"https://a.example\"\nlabel = \"{}\"\n",
            "x".repeat(61)
        );
        assert!(has(&errors(&long), "1 to 60 characters"));
    }

    #[test]
    fn skills_need_an_https_repo_and_a_relative_path() {
        let ok = "\n[[access]]\ntype = \"skill\"\nrepo = \"https://github.com/a/b\"\npath = \"skills/b\"\n";
        assert!(errors(ok).is_empty(), "{:?}", errors(ok));

        let e = errors("\n[[access]]\ntype = \"skill\"\nrepo = \"git@github.com:a/b\"\n");
        assert!(has(&e, "repo must start with https://"), "{e:?}");

        let e = errors(
            "\n[[access]]\ntype = \"skill\"\nrepo = \"https://github.com/a/b\"\npath = \"../x\"\n",
        );
        assert!(has(&e, "relative to the repository root"), "{e:?}");
    }

    #[test]
    fn when_must_refer_to_earlier_questions() {
        let e = errors(
            r#"
[[questions]]
id = "smtp_host"
type = "text"
prompt = "Host"
when = { enable_email = true }

[[questions]]
id = "enable_email"
type = "toggle"
prompt = "Email?"
"#,
        );
        assert!(has(&e, "declared earlier"), "{e:?}");
    }

    #[test]
    fn when_values_are_type_checked() {
        let e = errors(
            r#"
[[questions]]
id = "enable_email"
type = "toggle"
prompt = "Email?"

[[questions]]
id = "provider"
type = "select"
prompt = "Provider"
options = ["smtp", "ses"]
when = { enable_email = "yes" }

[[questions]]
id = "smtp_host"
type = "text"
prompt = "Host"
when = { provider = "sendgrid" }
"#,
        );
        assert!(has(&e, "is a toggle"), "{e:?}");
        assert!(has(&e, "not one of its options"), "{e:?}");
    }

    #[test]
    fn defaults_are_type_checked() {
        let e = errors(
            r#"
[[questions]]
id = "plan"
type = "select"
prompt = "Plan"
options = ["a", "b"]
default = "c"

[[questions]]
id = "workers"
type = "number"
prompt = "Workers"
min = 1
max = 8
default = 20
"#,
        );
        assert!(has(&e, "not one of the options"), "{e:?}");
        assert!(has(&e, "outside min/max"), "{e:?}");
    }

    #[test]
    fn hidden_answers_only_as_whole_env_values() {
        let e = errors(
            r#"
[[questions]]
id = "enable_email"
type = "toggle"
prompt = "Email?"

[[questions]]
id = "smtp_host"
type = "text"
prompt = "Host"
when = { enable_email = true }

[env]
SMTP_HOST = "${q.smtp_host}"
SMTP_URL = "smtp://${q.smtp_host}:587"
"#,
        );
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(
            e[0].contains("env.SMTP_URL") && e[0].contains("may be hidden"),
            "{e:?}"
        );
    }

    #[test]
    fn unknown_refs_and_generators() {
        let e = errors(
            r#"
[env]
A = "${q.missing}"
B = "${db.url}"
C = "${hexx:32}"
D = "${env.NOPE}"
"#,
        );
        assert!(has(&e, "no question with id `missing`"), "{e:?}");
        assert!(has(&e, "no [requires.db]"), "{e:?}");
        assert!(has(&e, "unknown generator `hexx`"), "{e:?}");
        assert!(has(&e, "no `NOPE` in [env]"), "{e:?}");
    }

    #[test]
    fn env_set_twice_is_an_error() {
        let e = errors(
            r#"
[[questions]]
id = "domain"
type = "domain"
prompt = "Domain"
env = "APP_URL"

[env]
APP_URL = "https://example.com"
"#,
        );
        assert!(has(&e, "set in more than one place"), "{e:?}");
    }

    #[test]
    fn requirement_rules() {
        let e = errors(
            r#"
[requires.hex]
engine = "postgres"
modes = ["provision"]
default = "existing"
"#,
        );
        assert!(has(&e, "reserved"), "{e:?}");
        assert!(has(&e, "default must be one of"), "{e:?}");
    }
}
