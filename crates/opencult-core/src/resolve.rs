//! Turn a manifest plus answers into a [`DeployPlan`].
//!
//! Where a question's value comes from, first match wins (docs/03-template-spec.md):
//!   1. explicit answers (`--set`, an answers file, the interactive prompt)
//!   2. the deployer's own defaults (profile)
//!   3. the answer from the previous deploy (state)
//!   4. the template's `default` (literal, reference or generator)
//!
//! Generated values are recorded in [`State`] and reused on the next deploy, so
//! redeploying never rotates a secret by accident.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use toml::Value;

use crate::condition::Condition;
use crate::diagnostics::Diagnostic;
use crate::generate::{self, Host};
use crate::manifest::{Access, Engine, Manifest, Question, QuestionKind, RequireMode, Requirement};
use crate::template::{self, Generator, Ref};

pub const PLAN_SCHEMA: &str = "opencult/plan/v0";
pub const STATE_SCHEMA: &str = "opencult/state/v0";
pub const REDACTED: &str = "••••••";

/// What a deployment remembers between deploys. Contains secrets: store it like one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub schema: String,
    pub listing: String,
    #[serde(default)]
    pub answers: BTreeMap<String, Value>,
    #[serde(default)]
    pub generated: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct Inputs {
    /// Explicit answers by question id. Strings are fine for every type (`"yes"`, `"8"`).
    pub answers: BTreeMap<String, Value>,
    /// Interactive mode: questions the deployer left blank, meaning "use the default".
    pub use_default: BTreeSet<String>,
    /// The deployer's own defaults, by question id. `email` also fills any `type = "email"` question.
    pub profile: BTreeMap<String, Value>,
    /// State from the previous deploy.
    pub state: Option<State>,
    /// Env vars the deployer overrides. Applied last.
    pub env_overrides: BTreeMap<String, String>,
    /// Ask about every visible question instead of silently using defaults.
    pub interactive: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Suggestion {
    None,
    Value {
        value: Value,
        from: Source,
    },
    /// The default contains a generator; leaving it blank generates a value.
    Generated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Profile,
    Previous,
    Default,
}

/// The resolver needs an answer before it can continue.
#[derive(Debug, Clone)]
pub struct Ask {
    pub question: Question,
    pub suggestion: Suggestion,
    /// Why the previous answer was rejected, if it was.
    pub error: Option<String>,
}

#[derive(Debug)]
pub enum Outcome {
    Done(Box<Resolution>),
    Ask(Box<Ask>),
}

#[derive(Debug, Clone, Serialize)]
pub struct Resolution {
    pub plan: DeployPlan,
    pub state: State,
    /// Secrets generated for questions this run (e.g. an admin password). Show them to the deployer once.
    pub show_once: Vec<ShownOnce>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShownOnce {
    pub question: String,
    pub prompt: String,
    pub value: String,
}

/// Provider-neutral output: everything a target needs to run the listing.
#[derive(Debug, Clone, Serialize)]
pub struct DeployPlan {
    pub schema: &'static str,
    pub listing: String,
    /// Compose file to run, relative to the manifest. The env below is its `.env`.
    pub compose: Option<String>,
    pub env: BTreeMap<String, EnvVar>,
    pub dependencies: Vec<PlannedDependency>,
    pub domains: Vec<PlannedDomain>,
    pub mounts: Vec<PlannedMount>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EnvVar {
    pub value: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedDependency {
    pub name: String,
    pub engine: Engine,
    pub version: Option<String>,
    pub mode: RequireMode,
    pub url: String,
    pub host: String,
    pub port: Option<u16>,
    pub user: String,
    pub password: String,
    pub database: String,
}

impl PlannedDependency {
    fn field(&self, f: &str) -> String {
        match f {
            "url" => self.url.clone(),
            "host" => self.host.clone(),
            "port" => self.port.map(|p| p.to_string()).unwrap_or_default(),
            "user" => self.user.clone(),
            "password" => self.password.clone(),
            _ => self.database.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedDomain {
    pub service: String,
    pub port: u16,
    pub host: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedMount {
    pub path: String,
    pub content: String,
}

impl DeployPlan {
    /// A copy safe to print or log: secret values replaced with `••••••`.
    pub fn redacted(&self) -> DeployPlan {
        let mut p = self.clone();
        for v in p.env.values_mut() {
            if v.secret {
                v.value = REDACTED.into();
            }
        }
        for d in &mut p.dependencies {
            if !d.password.is_empty() {
                d.url = d.url.replace(&d.password, REDACTED);
                d.password = REDACTED.into();
            }
        }
        p
    }
}

/// Every question a deployer may be asked: the manifest's own, then for each dependency
/// `<name>.mode` (when there's a choice) and `<name>.url` (when "existing" is possible).
pub fn prompts(m: &Manifest) -> Vec<Question> {
    let mut out = m.questions.clone();
    for (name, r) in &m.requires {
        let engine = engine_label(r.engine);
        if r.modes.len() > 1 {
            let default = r.default.unwrap_or(r.modes[0]);
            out.push(Question {
                id: format!("{name}.mode"),
                kind: QuestionKind::Select,
                prompt: format!("{engine}: create a new one, or use one you already have?"),
                required: true,
                default: Some(Value::String(mode_str(default).into())),
                options: r.modes.iter().map(|m| mode_str(*m).to_string()).collect(),
                when: r.when.clone(),
                ..Default::default()
            });
        }
        if r.modes.contains(&RequireMode::Existing) {
            let mut when = r.when.clone().unwrap_or_default();
            if r.modes.len() > 1 {
                when.insert(format!("{name}.mode"), Value::String("existing".into()));
            }
            out.push(Question {
                id: format!("{name}.url"),
                kind: QuestionKind::Secret,
                prompt: format!("{engine} connection URL"),
                help: Some(format!("e.g. {}", example_url(r.engine))),
                required: true,
                when: (!when.is_empty()).then_some(when),
                ..Default::default()
            });
        }
    }
    out
}

pub fn resolve(
    m: &Manifest,
    inputs: &Inputs,
    host: &mut dyn Host,
) -> Result<Outcome, Vec<Diagnostic>> {
    let prompts = prompts(m);
    let qdefs = prompts.iter().map(|q| (q.id.clone(), q.clone())).collect();
    let r = Resolver {
        m,
        inputs,
        host,
        prev: inputs.state.clone().unwrap_or_default(),
        qdefs,
        answers: BTreeMap::new(),
        hidden_values: BTreeMap::new(),
        visible: HashMap::new(),
        generated: BTreeMap::new(),
        env_done: BTreeMap::new(),
        deps: BTreeMap::new(),
        errors: Vec::new(),
        show_once: Vec::new(),
    };
    r.run(&prompts)
}

/// Normalize an answer to the question's type. Accepts strings for every type.
pub fn coerce(q: &Question, v: &Value) -> Result<Value, String> {
    use Value::{Boolean, Float, Integer, String as Str};
    match q.kind {
        QuestionKind::Toggle => match v {
            Boolean(b) => Ok(Boolean(*b)),
            Str(s) => match s.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" | "y" | "on" | "1" => Ok(Boolean(true)),
                "false" | "no" | "n" | "off" | "0" => Ok(Boolean(false)),
                _ => Err("answer yes or no".into()),
            },
            _ => Err("answer yes or no".into()),
        },
        QuestionKind::Number => {
            let n = match v {
                Integer(i) => Integer(*i),
                Float(f) => Float(*f),
                Str(s) => {
                    let s = s.trim();
                    if let Ok(i) = s.parse::<i64>() {
                        Integer(i)
                    } else if let Ok(f) = s.parse::<f64>() {
                        Float(f)
                    } else {
                        return Err(format!("`{s}` is not a number"));
                    }
                }
                _ => return Err("expected a number".into()),
            };
            let x = match n {
                Integer(i) => i as f64,
                Float(f) => f,
                _ => unreachable!(),
            };
            if q.min.is_some_and(|lo| x < lo) || q.max.is_some_and(|hi| x > hi) {
                return Err(format!(
                    "must be between {} and {}",
                    q.min.map_or("-∞".into(), |v| v.to_string()),
                    q.max.map_or("∞".into(), |v| v.to_string())
                ));
            }
            Ok(n)
        }
        _ => {
            let raw = match v {
                Str(s) => s.clone(),
                Integer(i) => i.to_string(),
                Float(f) => f.to_string(),
                Boolean(b) => b.to_string(),
                _ => return Err("expected a single value".into()),
            };
            let s = if q.kind == QuestionKind::Secret {
                raw
            } else {
                raw.trim().to_string()
            };
            if s.is_empty() {
                return Err("this can't be empty".into());
            }
            match q.kind {
                QuestionKind::Select if !q.options.contains(&s) => {
                    Err(format!("choose one of: {}", q.options.join(", ")))
                }
                QuestionKind::Email if !is_email(&s) => {
                    Err("expected an email address like you@example.com".into())
                }
                QuestionKind::Url if !s.contains("://") => {
                    Err("expected a URL like https://example.com".into())
                }
                QuestionKind::Domain => {
                    let d = s.trim_end_matches('/').to_ascii_lowercase();
                    if d.contains("://") {
                        Err("enter just the domain, without https://".into())
                    } else if d.contains('/')
                        || d.contains(char::is_whitespace)
                        || !(d.contains('.') || d == "localhost")
                    {
                        Err("expected a domain like app.example.com".into())
                    } else {
                        Ok(Str(d))
                    }
                }
                _ => Ok(Str(s)),
            }
        }
    }
}

/// The string an answer becomes in env vars and templates.
pub fn render(q: &Question, v: &Value) -> String {
    match v {
        Value::Boolean(b) => {
            let [on, off] = q
                .values
                .clone()
                .unwrap_or_else(|| ["true".into(), "false".into()]);
            if *b { on } else { off }
        }
        Value::String(s) => s.clone(),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        other => other.to_string(),
    }
}

// Short-lived and private; boxing Ask would only add noise.
#[allow(clippy::large_enum_variant)]
enum Step {
    Value { value: Value, generated: bool },
    Ask(Ask),
    Empty,
}

struct Expanded {
    /// None: the string was exactly one reference to a hidden question, so drop it.
    text: Option<String>,
    secret: bool,
}

struct Resolver<'a> {
    m: &'a Manifest,
    inputs: &'a Inputs,
    host: &'a mut dyn Host,
    prev: State,
    qdefs: HashMap<String, Question>,
    /// Answers of visible questions.
    answers: BTreeMap<String, Value>,
    /// `when_hidden` values of hidden questions (only feed their env var).
    hidden_values: BTreeMap<String, Value>,
    visible: HashMap<String, bool>,
    generated: BTreeMap<String, String>,
    env_done: BTreeMap<String, Option<EnvVar>>,
    deps: BTreeMap<String, PlannedDependency>,
    errors: Vec<Diagnostic>,
    show_once: Vec<ShownOnce>,
}

impl Resolver<'_> {
    fn run(mut self, prompts: &[Question]) -> Result<Outcome, Vec<Diagnostic>> {
        for q in prompts {
            let path = format!("answers.{}", q.id);
            let shown = match self.is_visible(q.when.as_ref()) {
                Ok(v) => v,
                Err(e) => {
                    self.errors.push(Diagnostic::error(&path, e));
                    false
                }
            };
            self.visible.insert(q.id.clone(), shown);
            if !shown {
                if let Some(wh) = &q.when_hidden {
                    match self.value_from(q, wh, &format!("q.{}.when_hidden", q.id)) {
                        Ok(Some(v)) => {
                            self.hidden_values.insert(q.id.clone(), v);
                        }
                        Ok(None) => {}
                        Err(e) => self.errors.push(Diagnostic::error(&path, e)),
                    }
                }
                continue;
            }
            match self.answer_for(q) {
                Ok(Step::Value { value, generated }) => {
                    if generated && q.kind == QuestionKind::Secret {
                        self.show_once.push(ShownOnce {
                            question: q.id.clone(),
                            prompt: q.prompt.clone(),
                            value: render(q, &value),
                        });
                    }
                    self.answers.insert(q.id.clone(), value);
                }
                Ok(Step::Ask(ask)) => return Ok(Outcome::Ask(Box::new(ask))),
                Ok(Step::Empty) => {}
                Err(e) => self.errors.push(Diagnostic::error(&path, e)),
            }
        }

        self.resolve_dependencies();
        let env = self.build_env();
        let m = self.m;
        let mut domains = Vec::new();
        for (i, d) in m.domains.iter().enumerate() {
            match self.expand(&d.host, &format!("domains[{i}].host"), &mut Vec::new()) {
                Ok(Expanded {
                    text: Some(host), ..
                }) => domains.push(PlannedDomain {
                    service: d.service.clone(),
                    port: d.port,
                    host,
                    path: d.path.clone(),
                }),
                Ok(_) => {}
                Err(e) => self
                    .errors
                    .push(Diagnostic::error(format!("domains[{i}].host"), e)),
            }
        }
        let mut mounts = Vec::new();
        for (i, mount) in m.mounts.iter().enumerate() {
            match self.expand(
                &mount.content,
                &format!("mounts[{i}].content"),
                &mut Vec::new(),
            ) {
                Ok(Expanded {
                    text: Some(content),
                    ..
                }) => mounts.push(PlannedMount {
                    path: mount.path.clone(),
                    content,
                }),
                Ok(_) => {}
                Err(e) => self
                    .errors
                    .push(Diagnostic::error(format!("mounts[{i}].content"), e)),
            }
        }
        if !self.errors.is_empty() {
            return Err(self.errors);
        }

        let plan = DeployPlan {
            schema: PLAN_SCHEMA,
            listing: m.listing.id.clone(),
            compose: m.access.iter().find_map(|a| match a {
                Access::Compose { file } => Some(file.clone()),
                _ => None,
            }),
            env,
            dependencies: self.deps.into_values().collect(),
            domains,
            mounts,
        };
        let state = State {
            schema: STATE_SCHEMA.into(),
            listing: m.listing.id.clone(),
            answers: self.answers,
            generated: self.generated,
        };
        Ok(Outcome::Done(Box::new(Resolution {
            plan,
            state,
            show_once: self.show_once,
        })))
    }

    fn is_visible(&self, when: Option<&toml::Table>) -> Result<bool, String> {
        let Some(t) = when else { return Ok(true) };
        let c = Condition::parse(t)?;
        Ok(c.references()
            .iter()
            .all(|r| self.visible.get(*r).copied().unwrap_or(false))
            && c.matches(&self.answers))
    }

    fn answer_for(&mut self, q: &Question) -> Result<Step, String> {
        let inputs = self.inputs;
        if let Some(raw) = inputs.answers.get(&q.id) {
            return match coerce(q, raw) {
                Ok(value) => Ok(Step::Value {
                    value,
                    generated: false,
                }),
                Err(e) if inputs.interactive => Ok(Step::Ask(Ask {
                    question: q.clone(),
                    suggestion: self.suggest(q)?,
                    error: Some(e),
                })),
                Err(e) => Err(e),
            };
        }
        let suggestion = self.suggest(q)?;
        if inputs.interactive && !inputs.use_default.contains(&q.id) {
            return Ok(Step::Ask(Ask {
                question: q.clone(),
                suggestion,
                error: None,
            }));
        }
        match suggestion {
            Suggestion::Value { value, .. } => Ok(Step::Value {
                value,
                generated: false,
            }),
            Suggestion::Generated => {
                let Some(Value::String(s)) = &q.default else {
                    unreachable!("Generated implies a string default")
                };
                let e = self.expand(s, &format!("q.{}.default", q.id), &mut Vec::new())?;
                let text = e.text.ok_or("the default refers to a hidden question")?;
                Ok(Step::Value {
                    value: coerce(q, &Value::String(text))?,
                    generated: true,
                })
            }
            Suggestion::None if q.required && inputs.interactive => Ok(Step::Ask(Ask {
                question: q.clone(),
                suggestion,
                error: Some("this one is required".into()),
            })),
            Suggestion::None if q.required => {
                Err(format!("missing answer: `{}` ({})", q.id, q.prompt))
            }
            Suggestion::None => Ok(Step::Empty),
        }
    }

    fn suggest(&mut self, q: &Question) -> Result<Suggestion, String> {
        let inputs = self.inputs;
        let profile = inputs.profile.get(&q.id).or_else(|| {
            (q.kind == QuestionKind::Email)
                .then(|| inputs.profile.get("email"))
                .flatten()
        });
        if let Some(Ok(value)) = profile.map(|v| coerce(q, v)) {
            return Ok(Suggestion::Value {
                value,
                from: Source::Profile,
            });
        }
        if let Some(Ok(value)) = self.prev.answers.get(&q.id).map(|v| coerce(q, v)) {
            return Ok(Suggestion::Value {
                value,
                from: Source::Previous,
            });
        }
        match &q.default {
            None => Ok(Suggestion::None),
            Some(Value::String(s)) if s.contains("${") => {
                let has_generator = template::placeholders(s)?
                    .iter()
                    .any(|p| matches!(template::parse_ref(&p.inner), Ok(Ref::Generator(_))));
                if has_generator {
                    return Ok(Suggestion::Generated);
                }
                match self
                    .expand(s, &format!("q.{}.default", q.id), &mut Vec::new())?
                    .text
                {
                    Some(t) => Ok(Suggestion::Value {
                        value: coerce(q, &Value::String(t))?,
                        from: Source::Default,
                    }),
                    None => Ok(Suggestion::None),
                }
            }
            Some(v) => Ok(Suggestion::Value {
                value: coerce(q, v)?,
                from: Source::Default,
            }),
        }
    }

    fn value_from(&mut self, q: &Question, v: &Value, key: &str) -> Result<Option<Value>, String> {
        if let Value::String(s) = v
            && s.contains("${")
        {
            return match self.expand(s, key, &mut Vec::new())?.text {
                Some(t) => coerce(q, &Value::String(t)).map(Some),
                None => Ok(None),
            };
        }
        coerce(q, v).map(Some)
    }

    fn expand(&mut self, s: &str, key: &str, stack: &mut Vec<String>) -> Result<Expanded, String> {
        let found = template::placeholders(s)?;
        let whole = found.len() == 1 && found[0].start == 0 && found[0].end == s.len();
        let mut out = String::new();
        let mut last = 0;
        let mut secret = false;
        for (n, ph) in found.iter().enumerate() {
            out.push_str(&s[last..ph.start].replace("$$", "$"));
            last = ph.end;
            let piece = match template::parse_ref(&ph.inner)? {
                Ref::Question(id) => {
                    let def = self.qdefs.get(&id).ok_or(format!("no question `{id}`"))?;
                    secret |= def.kind == QuestionKind::Secret;
                    match self.answers.get(&id) {
                        Some(v) => render(def, v),
                        None if whole => return Ok(Expanded { text: None, secret }),
                        None => return Err(format!("`${{q.{id}}}` has no answer")),
                    }
                }
                Ref::Dependency { name, field } => {
                    let d = self
                        .deps
                        .get(&name)
                        .ok_or(format!("dependency `{name}` isn't available here (inactive, or used before dependencies are resolved)"))?;
                    secret |= field == "password" || field == "url";
                    d.field(&field)
                }
                Ref::Env(k) => match self.env_value(&k, stack)? {
                    Some(v) => {
                        secret |= v.secret;
                        v.value
                    }
                    None if whole => return Ok(Expanded { text: None, secret }),
                    None => return Err(format!("`${{env.{k}}}` has no value")),
                },
                Ref::Generator(Generator::Jwt {
                    secret: secret_name,
                    payload: payload_name,
                }) => {
                    secret = true;
                    let gkey = format!("{key}#{n}");
                    let v = match self.prev.generated.get(&gkey) {
                        Some(v) => v.clone(),
                        None => {
                            let key_value = if secret_name.is_empty() {
                                generate::hex(&mut *self.host, 64)
                            } else {
                                self.env_or_literal(&secret_name, stack)?
                            };
                            let claims = if payload_name.is_empty() {
                                String::new()
                            } else {
                                self.env_or_literal(&payload_name, stack)?
                            };
                            let now = generate::unix_seconds(&self.host.now())?;
                            generate::jwt(&key_value, &claims, now)?
                        }
                    };
                    self.generated.insert(gkey, v.clone());
                    v
                }
                Ref::Generator(g) => {
                    secret |= g.is_secret();
                    if matches!(g, Generator::Domain) {
                        generate::run(&g, &mut *self.host)?
                    } else {
                        let gkey = format!("{key}#{n}");
                        let v = match self.prev.generated.get(&gkey) {
                            Some(v) => v.clone(),
                            None => generate::run(&g, &mut *self.host)?,
                        };
                        self.generated.insert(gkey, v.clone());
                        v
                    }
                }
                Ref::DokployAlias { name, use_instead } => {
                    return Err(format!(
                        "`${{{name}}}` is a Dokploy helper; use {use_instead}"
                    ));
                }
            };
            out.push_str(&piece);
        }
        out.push_str(&s[last..].replace("$$", "$"));
        Ok(Expanded {
            text: Some(out),
            secret,
        })
    }

    /// An [env] entry's value when `name` is one, otherwise `name` itself (as Dokploy's `jwt` does).
    fn env_or_literal(&mut self, name: &str, stack: &mut Vec<String>) -> Result<String, String> {
        if !self.m.env.contains_key(name) && !self.inputs.env_overrides.contains_key(name) {
            return Ok(name.to_string());
        }
        self.env_value(name, stack)?
            .map(|v| v.value)
            .ok_or_else(|| format!("`{name}` has no value for ${{jwt:…}}"))
    }

    fn env_value(&mut self, k: &str, stack: &mut Vec<String>) -> Result<Option<EnvVar>, String> {
        if let Some(v) = self.env_done.get(k) {
            return Ok(v.clone());
        }
        if let Some(o) = self.inputs.env_overrides.get(k) {
            let v = Some(EnvVar {
                value: o.clone(),
                secret: false,
            });
            self.env_done.insert(k.into(), v.clone());
            return Ok(v);
        }
        if stack.iter().any(|s| s == k) {
            return Err(format!(
                "env references form a cycle: {} -> {k}",
                stack.join(" -> ")
            ));
        }
        let m = self.m;
        let raw = m.env.get(k).ok_or(format!("no `{k}` in [env]"))?;
        stack.push(k.into());
        let result = match raw {
            Value::String(s) => {
                let e = self.expand(s, &format!("env.{k}"), stack)?;
                e.text.map(|value| EnvVar {
                    value,
                    secret: e.secret,
                })
            }
            Value::Boolean(b) => Some(EnvVar {
                value: b.to_string(),
                secret: false,
            }),
            Value::Integer(i) => Some(EnvVar {
                value: i.to_string(),
                secret: false,
            }),
            Value::Float(f) => Some(EnvVar {
                value: f.to_string(),
                secret: false,
            }),
            _ => return Err("env values must be strings, numbers or booleans".into()),
        };
        stack.pop();
        self.env_done.insert(k.into(), result.clone());
        Ok(result)
    }

    fn resolve_dependencies(&mut self) {
        let m = self.m;
        for (name, r) in &m.requires {
            match self.is_visible(r.when.as_ref()) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(e) => {
                    self.errors
                        .push(Diagnostic::error(format!("requires.{name}.when"), e));
                    continue;
                }
            }
            let Some(&first) = r.modes.first() else {
                continue;
            };
            let mode = if r.modes.len() > 1 {
                match self.answers.get(&format!("{name}.mode")) {
                    Some(Value::String(s)) if s == "existing" => RequireMode::Existing,
                    Some(Value::String(s)) if s == "provision" => RequireMode::Provision,
                    _ => r.default.unwrap_or(first),
                }
            } else {
                first
            };
            let dep = match mode {
                RequireMode::Provision => Ok(self.provision(name, r)),
                RequireMode::Existing => match self.answers.get(&format!("{name}.url")) {
                    Some(Value::String(url)) => existing(name, r, url),
                    _ => Err(format!("needs a connection URL: answer `{name}.url`")),
                },
            };
            match dep {
                Ok(d) => {
                    self.deps.insert(name.clone(), d);
                }
                Err(e) => self
                    .errors
                    .push(Diagnostic::error(format!("requires.{name}"), e)),
            }
        }
    }

    /// Credentials for a dependency the target will create. The password is generated once and kept.
    fn provision(&mut self, name: &str, r: &Requirement) -> PlannedDependency {
        let db = sanitize(&self.m.listing.id);
        let password = if r.engine == Engine::Sqlite {
            String::new()
        } else {
            let key = format!("requires.{name}.password");
            let p = match self.prev.generated.get(&key) {
                Some(p) => p.clone(),
                None => generate::alphanum(&mut *self.host, 32),
            };
            self.generated.insert(key, p.clone());
            p
        };
        let host = name.to_string();
        let (port, user, database, url) = match r.engine {
            Engine::Postgres => (
                Some(5432),
                db.clone(),
                db.clone(),
                format!("postgresql://{db}:{password}@{host}:5432/{db}"),
            ),
            Engine::Mysql | Engine::Mariadb => (
                Some(3306),
                db.clone(),
                db.clone(),
                format!("mysql://{db}:{password}@{host}:3306/{db}"),
            ),
            Engine::Mongodb => (
                Some(27017),
                db.clone(),
                db.clone(),
                format!("mongodb://{db}:{password}@{host}:27017/{db}?authSource=admin"),
            ),
            Engine::Redis => (
                Some(6379),
                String::new(),
                "0".into(),
                format!("redis://:{password}@{host}:6379/0"),
            ),
            Engine::Sqlite => (
                None,
                String::new(),
                format!("/data/{db}.db"),
                format!("sqlite:///data/{db}.db"),
            ),
        };
        PlannedDependency {
            name: name.into(),
            engine: r.engine,
            version: r.version.clone(),
            mode: RequireMode::Provision,
            url,
            host: if r.engine == Engine::Sqlite {
                String::new()
            } else {
                host
            },
            port,
            user,
            password,
            database,
        }
    }

    fn build_env(&mut self) -> BTreeMap<String, EnvVar> {
        let m = self.m;
        let inputs = self.inputs;
        let mut env = BTreeMap::new();
        for q in &m.questions {
            let Some(var) = &q.env else { continue };
            if let Some(v) = self
                .answers
                .get(&q.id)
                .or_else(|| self.hidden_values.get(&q.id))
            {
                env.insert(
                    var.clone(),
                    EnvVar {
                        value: render(q, v),
                        secret: q.kind == QuestionKind::Secret,
                    },
                );
            }
        }
        for (name, r) in &m.requires {
            if !self.deps.contains_key(name) {
                continue;
            }
            for (k, v) in &r.bind.env {
                match self.expand(v, &format!("requires.{name}.bind.{k}"), &mut Vec::new()) {
                    Ok(Expanded {
                        text: Some(value),
                        secret,
                    }) => {
                        env.insert(k.clone(), EnvVar { value, secret });
                    }
                    Ok(_) => {}
                    Err(e) => self.errors.push(Diagnostic::error(
                        format!("requires.{name}.bind.env.{k}"),
                        e,
                    )),
                }
            }
        }
        for k in m.env.keys() {
            match self.env_value(k, &mut Vec::new()) {
                Ok(Some(v)) => {
                    env.insert(k.clone(), v);
                }
                Ok(None) => {}
                Err(e) => self.errors.push(Diagnostic::error(format!("env.{k}"), e)),
            }
        }
        for (k, v) in &inputs.env_overrides {
            let secret = env.get(k).is_some_and(|e: &EnvVar| e.secret);
            env.insert(
                k.clone(),
                EnvVar {
                    value: v.clone(),
                    secret,
                },
            );
        }
        env
    }
}

struct UrlParts {
    scheme: String,
    user: String,
    password: String,
    host: String,
    port: Option<u16>,
    path: String,
}

/// Minimal parser for connection URLs: scheme://user:password@host:port/name?query
fn parse_url(s: &str) -> Result<UrlParts, String> {
    let (scheme, rest) = s
        .split_once("://")
        .ok_or("expected a URL like scheme://user:password@host:port/name")?;
    let (authority, tail) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (userinfo, hostport) = match authority.rfind('@') {
        Some(i) => (&authority[..i], &authority[i + 1..]),
        None => ("", authority),
    };
    let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
    let (host, port) = if let Some(inner) = hostport.strip_prefix('[') {
        let end = inner.find(']').ok_or("unclosed `[` in host")?;
        (&inner[..end], inner[end + 1..].strip_prefix(':'))
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostport, None),
        }
    };
    let port = match port {
        Some(p) if !p.is_empty() => Some(
            p.parse::<u16>()
                .map_err(|_| format!("`{p}` is not a valid port"))?,
        ),
        _ => None,
    };
    let path = tail.strip_prefix('/').unwrap_or(tail);
    let path = path.split('?').next().unwrap_or("");
    Ok(UrlParts {
        scheme: scheme.to_ascii_lowercase(),
        user: user.into(),
        password: password.into(),
        host: host.into(),
        port,
        path: path.into(),
    })
}

fn existing(name: &str, r: &Requirement, url: &str) -> Result<PlannedDependency, String> {
    let p = parse_url(url)?;
    let schemes: &[&str] = match r.engine {
        Engine::Postgres => &["postgres", "postgresql"],
        Engine::Mysql | Engine::Mariadb => &["mysql", "mariadb"],
        Engine::Mongodb => &["mongodb", "mongodb+srv"],
        Engine::Redis => &["redis", "rediss"],
        Engine::Sqlite => &["sqlite", "file"],
    };
    // Never echo the URL itself: it contains a password.
    if !schemes.contains(&p.scheme.as_str()) {
        return Err(format!(
            "expected a {}:// URL, got {}://…",
            schemes[0], p.scheme
        ));
    }
    let database = if r.engine == Engine::Sqlite {
        url.split_once("://").map_or("", |x| x.1).into()
    } else {
        p.path
    };
    Ok(PlannedDependency {
        name: name.into(),
        engine: r.engine,
        version: r.version.clone(),
        mode: RequireMode::Existing,
        url: url.into(),
        host: p.host,
        port: p.port,
        user: p.user,
        password: p.password,
        database,
    })
}

fn sanitize(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if s.starts_with(|c: char| c.is_ascii_alphabetic()) {
        s
    } else {
        format!("app_{s}")
    }
}

fn is_email(s: &str) -> bool {
    match s.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && domain.contains('.')
                && !domain.contains('@')
                && !s.contains(char::is_whitespace)
        }
        None => false,
    }
}

fn mode_str(m: RequireMode) -> &'static str {
    match m {
        RequireMode::Provision => "provision",
        RequireMode::Existing => "existing",
    }
}

fn engine_label(e: Engine) -> &'static str {
    match e {
        Engine::Postgres => "PostgreSQL",
        Engine::Mysql => "MySQL",
        Engine::Mariadb => "MariaDB",
        Engine::Mongodb => "MongoDB",
        Engine::Redis => "Redis",
        Engine::Sqlite => "SQLite",
    }
}

fn example_url(e: Engine) -> &'static str {
    match e {
        Engine::Postgres => "postgresql://user:password@host:5432/dbname",
        Engine::Mysql | Engine::Mariadb => "mysql://user:password@host:3306/dbname",
        Engine::Mongodb => "mongodb://user:password@host:27017/dbname",
        Engine::Redis => "redis://:password@host:6379/0",
        Engine::Sqlite => "sqlite:///data/app.db",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::TestHost;

    const UMAMI: &str = include_str!("../../../spec/examples/umami/opencult.toml");

    const EMAIL: &str = r#"
schema = "opencult/v0"
[listing]
id = "mailer"
name = "Mailer"
tagline = "t"
license = "MIT"
source = "https://example.com"
categories = ["x"]
[listing.charter]
cost = "free"
data = "no-data"
[[access]]
type = "compose"

[[questions]]
id = "admin_email"
type = "email"
prompt = "Admin email"

[[questions]]
id = "admin_password"
type = "secret"
prompt = "Admin password"
default = "${password:20}"
env = "ADMIN_PASSWORD"

[[questions]]
id = "enable_email"
type = "toggle"
prompt = "Send email?"
default = false
env = "MAIL_ENABLED"
values = ["1", "0"]

[[questions]]
id = "smtp_host"
type = "text"
prompt = "SMTP host"
required = true
env = "SMTP_HOST"
when = { enable_email = true }

[[questions]]
id = "smtp_port"
type = "number"
prompt = "SMTP port"
default = 587
env = "SMTP_PORT"
when = { enable_email = true }
when_hidden = 25

[env]
LOG_LEVEL = "info"
"#;

    fn manifest(src: &str) -> Manifest {
        crate::parse(src).unwrap()
    }

    fn answers(pairs: &[(&str, &str)]) -> BTreeMap<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), Value::String(v.to_string())))
            .collect()
    }

    fn done(m: &Manifest, inputs: &Inputs, seed: u64) -> Resolution {
        match resolve(m, inputs, &mut TestHost(seed)) {
            Ok(Outcome::Done(r)) => *r,
            Ok(Outcome::Ask(a)) => panic!("unexpected ask: {}", a.question.id),
            Err(e) => panic!("errors: {e:#?}"),
        }
    }

    fn env<'a>(r: &'a Resolution, k: &str) -> Option<&'a str> {
        r.plan.env.get(k).map(|v| v.value.as_str())
    }

    #[test]
    fn umami_provisions_postgres() {
        let m = manifest(UMAMI);
        let r = done(
            &m,
            &Inputs {
                answers: answers(&[("domain", "analytics.example.com")]),
                ..Default::default()
            },
            1,
        );
        let url = env(&r, "DATABASE_URL").unwrap();
        assert!(
            url.starts_with("postgresql://umami:") && url.ends_with("@db:5432/umami"),
            "{url}"
        );
        assert!(r.plan.env["DATABASE_URL"].secret);
        let secret = env(&r, "APP_SECRET").unwrap();
        assert_eq!(secret.len(), 64);
        assert!(r.plan.env["APP_SECRET"].secret);
        assert_eq!(env(&r, "DATABASE_TYPE"), Some("postgresql"));
        assert_eq!(r.plan.domains[0].host, "analytics.example.com");
        assert_eq!(r.plan.compose.as_deref(), Some("docker-compose.yml"));
        let redacted = r.plan.redacted();
        assert!(
            !redacted.env["DATABASE_URL"]
                .value
                .contains(&r.plan.dependencies[0].password)
        );
    }

    #[test]
    fn redeploy_keeps_generated_values() {
        let m = manifest(UMAMI);
        let first = done(
            &m,
            &Inputs {
                answers: answers(&[("domain", "a.example.com")]),
                ..Default::default()
            },
            1,
        );
        // No answers this time: the domain comes from state, secrets too, even with a different RNG.
        let second = done(
            &m,
            &Inputs {
                state: Some(first.state.clone()),
                ..Default::default()
            },
            999,
        );
        assert_eq!(env(&first, "APP_SECRET"), env(&second, "APP_SECRET"));
        assert_eq!(env(&first, "DATABASE_URL"), env(&second, "DATABASE_URL"));
        assert_eq!(second.plan.domains[0].host, "a.example.com");
    }

    #[test]
    fn existing_database() {
        let m = manifest(UMAMI);
        let url = "postgres://me:s3cret@db.internal:6543/analytics";
        let r = done(
            &m,
            &Inputs {
                answers: answers(&[
                    ("domain", "a.example.com"),
                    ("db.mode", "existing"),
                    ("db.url", url),
                ]),
                ..Default::default()
            },
            1,
        );
        assert_eq!(env(&r, "DATABASE_URL"), Some(url));
        let d = &r.plan.dependencies[0];
        assert_eq!(
            (d.host.as_str(), d.port, d.database.as_str()),
            ("db.internal", Some(6543), "analytics")
        );
    }

    #[test]
    fn wrong_scheme_doesnt_leak_the_url() {
        let m = manifest(UMAMI);
        let inputs = Inputs {
            answers: answers(&[
                ("domain", "a.example.com"),
                ("db.mode", "existing"),
                ("db.url", "mysql://u:hunter2@h/x"),
            ]),
            ..Default::default()
        };
        let Err(e) = resolve(&m, &inputs, &mut TestHost(1)) else {
            panic!()
        };
        assert!(
            e[0].message.contains("expected a postgres://") && !e[0].message.contains("hunter2")
        );
    }

    #[test]
    fn missing_required_answer() {
        let m = manifest(UMAMI);
        let Err(e) = resolve(&m, &Inputs::default(), &mut TestHost(1)) else {
            panic!()
        };
        assert!(
            e.iter()
                .any(|d| d.message.contains("missing answer: `domain`")),
            "{e:?}"
        );
    }

    #[test]
    fn interactive_asks_in_order() {
        let m = manifest(UMAMI);
        let mut inputs = Inputs {
            interactive: true,
            ..Default::default()
        };
        let ask = |inputs: &Inputs| match resolve(&m, inputs, &mut TestHost(1)).unwrap() {
            Outcome::Ask(a) => Some(*a),
            Outcome::Done(_) => None,
        };
        let a = ask(&inputs).unwrap();
        assert_eq!(
            (a.question.id.as_str(), &a.suggestion),
            ("domain", &Suggestion::None)
        );
        inputs
            .answers
            .insert("domain".into(), Value::String("a.example.com".into()));
        let a = ask(&inputs).unwrap();
        assert_eq!(a.question.id, "db.mode");
        assert_eq!(
            a.suggestion,
            Suggestion::Value {
                value: Value::String("provision".into()),
                from: Source::Default
            }
        );
        inputs.use_default.insert("db.mode".into());
        assert!(ask(&inputs).is_none());
    }

    #[test]
    fn hidden_questions_and_when_hidden() {
        let m = manifest(EMAIL);
        let profile: BTreeMap<String, Value> =
            [("email".to_string(), Value::String("me@example.com".into()))].into();
        let off = done(
            &m,
            &Inputs {
                profile: profile.clone(),
                ..Default::default()
            },
            1,
        );
        assert_eq!(
            off.state.answers["admin_email"],
            Value::String("me@example.com".into())
        );
        assert_eq!(env(&off, "MAIL_ENABLED"), Some("0"));
        assert_eq!(env(&off, "SMTP_HOST"), None);
        assert_eq!(env(&off, "SMTP_PORT"), Some("25"));

        let on = done(
            &m,
            &Inputs {
                profile,
                answers: answers(&[("enable_email", "yes"), ("smtp_host", "smtp.example.com")]),
                ..Default::default()
            },
            1,
        );
        assert_eq!(env(&on, "MAIL_ENABLED"), Some("1"));
        assert_eq!(env(&on, "SMTP_HOST"), Some("smtp.example.com"));
        assert_eq!(env(&on, "SMTP_PORT"), Some("587"));
    }

    #[test]
    fn generated_secret_is_shown_once() {
        let m = manifest(EMAIL);
        let inputs = Inputs {
            answers: answers(&[("admin_email", "a@b.co")]),
            ..Default::default()
        };
        let first = done(&m, &inputs, 1);
        assert_eq!(first.show_once.len(), 1);
        assert_eq!(first.show_once[0].value.len(), 20);
        let second = done(
            &m,
            &Inputs {
                state: Some(first.state.clone()),
                ..inputs
            },
            2,
        );
        assert!(second.show_once.is_empty());
        assert_eq!(
            env(&first, "ADMIN_PASSWORD"),
            env(&second, "ADMIN_PASSWORD")
        );
    }

    #[test]
    fn env_overrides_win() {
        let m = manifest(EMAIL);
        let mut inputs = Inputs {
            answers: answers(&[("admin_email", "a@b.co")]),
            ..Default::default()
        };
        inputs
            .env_overrides
            .insert("LOG_LEVEL".into(), "debug".into());
        assert_eq!(env(&done(&m, &inputs, 1), "LOG_LEVEL"), Some("debug"));
    }

    #[test]
    fn coerce_rules() {
        let q = |kind| Question {
            kind,
            ..Default::default()
        };
        assert_eq!(
            coerce(&q(QuestionKind::Toggle), &Value::String("Yes".into())),
            Ok(Value::Boolean(true))
        );
        assert!(coerce(&q(QuestionKind::Email), &Value::String("nope".into())).is_err());
        assert!(
            coerce(
                &q(QuestionKind::Domain),
                &Value::String("https://x.com".into())
            )
            .is_err()
        );
        assert_eq!(
            coerce(
                &q(QuestionKind::Domain),
                &Value::String("App.Example.com/".into())
            ),
            Ok(Value::String("app.example.com".into()))
        );
        assert_eq!(
            coerce(&q(QuestionKind::Number), &Value::String("8".into())),
            Ok(Value::Integer(8))
        );
    }
}
