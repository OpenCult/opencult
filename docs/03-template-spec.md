# Manifest spec: `opencult.toml` (draft v0)

Builds on Dokploy's template format (`docker-compose.yml` + `template.toml` with `[variables]`, `[config.env]`, `[[config.domains]]`, helpers like `${password:32}`) and adds four things:

1. **`[listing]`**: catalog metadata for *any* kind of software, not just Docker
2. **`[[access]]`**: the ways to get it (hosted URL, compose, brew, winget, npx, ...)
3. **`[[questions]]`**: typed prompts whose answers feed env vars and flags
4. **`[requires.*]`**: dependencies like a database, with "provision vs use existing" and binding into env

One file, TOML (same as Dokploy, comment-friendly). Full example: [`spec/examples/umami/opencult.toml`](../spec/examples/umami/opencult.toml).

## `[listing]`

```toml
schema = "opencult/v0"

[listing]
id = "umami"                       # unique, kebab-case, = directory name
name = "Umami"                     # up to 40 characters
tagline = "Simple, privacy-focused web analytics"
categories = ["analytics"]         # 1 to 4, from validate::CATEGORIES
license = "MIT"                    # SPDX id
source = "https://github.com/umami-software/umami"
alternative_to = ["Google Analytics"]

[listing.charter]
cost = "free"                      # free | free-fair-use
open_core = false                  # true: free version complete, extras sold separately (badge)
data = "no-data"                   # no-data | opt-in | disclosed
```

Limits keep listings readable everywhere they appear: `name` up to 40 characters (error), `tagline` up to 120 and `description` up to 500 (warnings), and 1 to 4 `categories`, each kebab-case and at most 24 characters (error). Categories come from a fixed list in `crates/opencult-core/src/validate.rs`; a new one is a warning, so it can be proposed in the same pull request that adds the listing.

## `[[access]]`

Each entry is one way to get the thing. A listing needs at least one.

| `type` | Fields | Used by |
|---|---|---|
| `web` | `url`, `host` (`opencult` or a provider name), optional `label` (link text, up to 60 characters) | website "Use it now" link |
| `compose` | `file` (default `docker-compose.yml`) | `opencult deploy`, provider API |
| `brew` / `winget` / `flatpak` / `apt` / `fdroid` | `package`, optional `cask = true` | `opencult install` |
| `download` | `[[access.assets]]` with `os`, `url`, optional `arch` and `label` (when the file name doesn't say what it is) | app + website |
| `npx` / `uvx` / `cargo` | `package` | CLIs, MCP servers |
| `mcp` | `command` or `url`, `transport` | MCP listings: generates client config |
| `skill` | `repo` (https git URL), optional `path` to the folder holding `SKILL.md` | agent skills: website shows the clone command |

### Hosted instances (proposed, not in the schema yet)

Many listings are meant to be **used, not hosted**: an MCP server you connect to by URL, a browser tool you open, an API you call. OpenCult, or a third party, runs a public instance that anyone can use for free, so nobody has to deploy anything. Self-hosting stays available as another `[[access]]` entry.

An access entry with a URL (`web`, `mcp`, and later `api`) gets an `instance` table that says who runs it and what it keeps:

```toml
[[access]]
type = "mcp"
url = "https://mcp.opencult.org/excalidraw"
transport = "streamable-http"

[access.instance]
operator = "opencult"          # or the third party's name; "contact" for the operator's address
state = "ephemeral"            # stateless | ephemeral | persistent
retention = "24h"              # required for ephemeral: how long anything you send is kept
limits = "60 requests/min per IP, same for everyone"
auth = "none"                  # none | free-account
status = "https://status.opencult.org"
```

- **`stateless`**: nothing is kept between requests. The default we aim for.
- **`ephemeral`**: temporary state (a session, an uploaded file) deleted after `retention`.
- **`persistent`**: keeps user data (accounts, saved documents). Needs a data posture other than `no-data` and a clear deletion path.

The catalog shows a hosted instance first ("Use it now": open the URL, or copy the MCP client config), then install and deploy options. The charter rules apply to the instance itself: free for everyone on that instance, limits that apply to everyone equally, and no data kept beyond what `state` and `retention` say.

## `[[questions]]`

```toml
[[questions]]
id = "domain"
type = "domain"          # text | secret | toggle | select | number | domain | url | email
prompt = "Domain to serve Umami on"
required = true

[[questions]]
id = "allow_signups"
type = "toggle"
prompt = "Let anyone create an account?"
default = false
env = "ALLOW_SIGNUPS"    # shorthand: answer goes straight into this env var
```

Answers are referenced elsewhere as `${q.<id>}`. `env = "X"` is shorthand for adding `X = "${q.<id>}"` to `[env]`. Toggles render as `"true"`/`"false"` unless `values = ["1", "0"]` is set.

**Secrets:** `type = "secret"` answers are never written to logs, plan URLs or our servers. In the website wizard they stay in the browser (core runs in WASM).

### Conditional questions

Some questions only make sense depending on an earlier answer (SMTP host only if "send email" is on).

A question with `when` is shown only if the condition matches earlier answers. Conditions are **TOML tables, not expression strings**, so they can be validated with a JSON Schema and evaluated in a few lines by any provider without an expression parser.

```toml
[[questions]]
id = "enable_email"
type = "toggle"
prompt = "Send emails (password resets, invites)?"
default = false

[[questions]]
id = "email_provider"
type = "select"
prompt = "Email provider"
options = ["smtp", "ses", "resend"]
when = { enable_email = true }

[[questions]]
id = "smtp_host"
type = "text"
prompt = "SMTP host"
required = true
env = "SMTP_HOST"
when = { enable_email = true, email_provider = "smtp" }   # all keys must match (AND)

[[questions]]
id = "email_api_key"
type = "secret"
prompt = "API key"
required = true
env = "EMAIL_API_KEY"
when = { email_provider = ["ses", "resend"] }               # array = any of these values
```

**Matching rules**

| Form | Meaning |
|---|---|
| `{ a = true }` | answer `a` equals `true` |
| `{ a = true, b = "x" }` | every key matches (AND) |
| `{ b = ["x", "y"] }` | answer is one of the listed values |
| `{ any = [ {...}, {...} ] }` | at least one sub-condition matches (OR) |
| `{ not = {...} }` | the sub-condition does not match |

- `when` may only refer to questions **declared earlier** in the file. Core rejects forward references and cycles at validation time, so questions can always be asked top to bottom in one pass.
- A question is hidden if it refers to a question that is itself hidden. Hidden-ness cascades: turning `enable_email` off hides `email_provider`, `smtp_host` and `email_api_key`.
- `[requires.*]` tables accept `when` too (e.g. a Redis cache only if `enable_queue = true`).

**Hidden questions**

- `required` applies only to visible questions. A hidden question is never asked and never fails validation.
- A hidden question has **no answer**: by default its `env` var is left out of the `DeployPlan` entirely (not set to `""`, not set to its `default`). Apps usually read "variable missing" as "feature off", but read an empty string as a broken value.
- If the app *needs* the variable even when the feature is off, set `when_hidden` to the value to use instead (a literal, reference or generator):

  ```toml
  [[questions]]
  id = "smtp_port"
  type = "number"
  prompt = "SMTP port"
  default = 587
  env = "SMTP_PORT"
  when = { enable_email = true }
  when_hidden = 587        # this app crashes at startup if SMTP_PORT is unset
  ```
- `${q.<id>}` pointing to a hidden question inside `[env]` drops that env entry too. Anywhere else (e.g. inside a longer string), referencing a possibly hidden question is a validation error. Give it a matching `when`.

## `[requires.*]`

Declares a dependency. Core turns it into questions automatically; template authors never write the "existing or new?" prompt themselves.

```toml
[requires.db]
engine = "postgres"               # postgres | mysql | mariadb | mongodb | redis | sqlite
version = ">=14"
modes = ["provision", "existing"] # what the deployer may choose
default = "provision"

# How the connection reaches the app:
[requires.db.bind]
env.DATABASE_URL = "${db.url}"           # postgresql://user:pass@host:5432/name
# or split fields, for apps that want them:
# env.DB_HOST = "${db.host}"
# env.DB_PASSWORD = "${db.password}"
```

- **`provision`**: core (or the provider) adds the database: a compose service locally, a managed DB on a provider. Credentials generated.
- **`existing`**: core asks one `url`-type question ("Postgres connection URL"), validates the scheme, and parses it into `db.host`, `db.port`, `db.user`, ... so split-field bindings still work.

Either way the app sees the same env vars. That's the point: **the template describes the need, not the solution.**

**The questions core generates.** For `[requires.db]` with both modes allowed, the deployer is asked `db.mode` (select: provision / existing) and, only when they pick existing, `db.url` (treated as a secret). Answer them like any other question: `--set db.mode=existing --set db.url=postgres://…`, or in an answers file:

```toml
domain = "analytics.example.com"
[db]
mode = "existing"
url = "postgresql://me:secret@10.0.0.5:5432/analytics"
```

The table key is the name used in references: `[requires.db]` → `${db.url}`, `[requires.cache]` with `engine = "redis"` → `${cache.url}`. Pick any snake_case name except `q`, `env` and generator names.

## Defaults and generators

### Generators

A generator produces a value at deploy time. It can be used anywhere a string is accepted: a question's `default`, `[env]`, bindings, domains, mounts.

| Generator | Produces | Example output |
|---|---|---|
| `${hex:N}` | N random hex characters | `${hex:32}` → `9f3c1a…` (32 chars) |
| `${password:N}` | N chars, letters + digits, safe in URLs and shells | `${password:24}` |
| `${alphanum:N}` | N chars `[a-zA-Z0-9]` | `${alphanum:16}` |
| `${base64:N}` | N random bytes, base64-encoded | `${base64:64}` (for APP_SECRET-style keys) |
| `${uuid}` | UUID v4 | `3b2f…-…` |
| `${int:MIN-MAX}` | random integer in range | `${int:20000-29999}` |
| `${port}` | a free port on the target | `${port}` |
| `${timestamp}` | deploy time, ISO 8601 | |
| `${jwt:SECRET:PAYLOAD}` | an HS256 JWT (Dokploy-compatible). SECRET and PAYLOAD name `[env]` entries (or are literal); PAYLOAD is a JSON object, and `iat`/`exp` (ten years) are added if missing | Supabase-style anon keys |
| `${domain}` | the primary domain the target assigns | `umami-x7.provider.app` |

Dokploy helper names (`hash`, `randomPort`, `timestamps`, `timestampms`, `email`, `username`) are accepted when importing Dokploy blueprints and rewritten to the equivalents above.

**Generated values are stable.** A generator runs once, on first deploy. The result is stored (in the CLI's local state file, or the provider's secret store) and reused on every redeploy. Otherwise redeploying would rotate `APP_SECRET`, log everyone out and make encrypted data unreadable. `opencult deploy --regenerate APP_SECRET` rotates one value on purpose.

**Generated values are secrets by default.** Anything produced by `hex`, `password`, `alphanum`, `base64` or `jwt` is marked `secret: true` in the `DeployPlan` and is never logged.

### References

| Syntax | Meaning |
|---|---|
| `${q.<id>}` | the answer to a question |
| `${<require>.url\|host\|port\|user\|password\|name}` | a bound dependency (`${db.url}`) |
| `${env.<NAME>}` | another resolved env var |

References and generators combine: `default = "admin@${q.domain}"`, `REDIS_URL = "redis://:${password:32}@cache:6379"`.

### Question defaults

A question's `default` is used when the deployer leaves it blank, and in non-interactive mode (`opencult deploy --yes`). A default can be a literal, a reference, or a generator:

```toml
[[questions]]
id = "admin_email"
type = "email"
prompt = "Admin email"
default = "admin@${q.domain}"        # built from an earlier answer

[[questions]]
id = "admin_password"
type = "secret"
prompt = "Admin password (leave blank to generate one)"
default = "${password:20}"           # generated if left blank, shown once after deploy
env = "ADMIN_PASSWORD"

[[questions]]
id = "workers"
type = "number"
prompt = "Worker processes"
default = 2
min = 1
max = 32
```

- A question with a `default` is never blocking, even when `required = true`: blank means "use the default". `required` with no default means the deployer must type something.
- When a default is a generator, prompts say so ("leave blank to generate"), and generated values for questions are shown to the deployer **once**, at the end of the deploy, because they usually need them to log in.
- Defaults may reference earlier questions only (same rule as `when`).

### Where a value comes from (precedence)

When core resolves a question, it takes the first one that exists:

1. **Explicit answer**: typed in the prompt or form, or `--set admin_email=me@x.com`
2. **Answers file**: `opencult deploy umami --answers prod.toml` (for repeatable deploys and CI)
3. **Deployer's own defaults**: `~/.config/opencult/defaults.toml`, keyed by question `type` or well-known id, e.g. `email = "me@x.com"`, `timezone = "Africa/Lagos"`. The deployer sets these once and stops retyping them across templates. On the website and providers, the same thing comes from account settings.
4. **Stored value from a previous deploy**: so a redeploy doesn't re-ask or regenerate
5. **Template `default`**: literal, reference or generator

Then, if nothing matched: ask (interactive), or fail with "missing answer: admin_email" (non-interactive).
### `[env]` defaults and overrides

Every `[env]` entry is a default. Deployers can override any of them without the template author having to turn it into a question:

```
opencult deploy umami --env LOG_LEVEL=debug
```

Questions are for things the deployer *should* think about. `[env]` is for sensible defaults they *can* change. Keep the question list short.

## `[env]`, `[[domains]]`, `[[mounts]]`

Same meaning as Dokploy's `[config.env]`, `[[config.domains]]`, `[[config.mounts]]`, moved to the top level. A Dokploy `template.toml` can be converted mechanically, which lets us import their existing blueprints as a starting catalog (after charter review: not every template there qualifies).

## Output: `DeployPlan`

Resolving a manifest plus answers produces provider-neutral JSON, the contract between core and every deploy target. Real output of `opencult plan spec/examples/umami --set domain=analytics.example.com --yes`:

```json
{
  "schema": "opencult/plan/v0",
  "listing": "umami",
  "compose": "docker-compose.yml",
  "env": {
    "APP_SECRET": { "value": "••••••", "secret": true },
    "DATABASE_TYPE": { "value": "postgresql" },
    "DATABASE_URL": { "value": "••••••", "secret": true }
  },
  "dependencies": [
    {
      "name": "db", "engine": "postgres", "version": ">=14", "mode": "provision",
      "url": "postgresql://umami:••••••@db:5432/umami",
      "host": "db", "port": 5432, "user": "umami", "password": "••••••", "database": "umami"
    }
  ],
  "domains": [{ "service": "umami", "port": 3000, "host": "analytics.example.com", "path": null }],
  "mounts": []
}
```

- **`env` is the compose file's `.env`.** The compose file reads `${DATABASE_URL}`; the target writes `env` next to it. Core never parses compose YAML, which keeps it small enough for WASM.
- **`dependencies`** tells the target what to create. A provisioned database's host is the requirement's name (`db`), so the target adds a service with that name (a compose service locally, or a managed instance it points `db` at).
- **Secrets are flagged**, and `redacted()` (the default when printing) masks them. `--show-secrets` prints them.

## State

Every resolve also returns a **state**: all answers plus every generated value. Feed it back on the next deploy and nothing is re-asked or regenerated. Generated values are keyed by where they appear (`env.APP_SECRET#0`, `requires.db.password`), so adding a new generator to a template doesn't disturb existing ones.

The CLI stores it with `--state FILE` (permissions `0600`: it contains secrets). Providers keep it in their secret store.

## Precedence, as implemented

For each visible question, first match wins: explicit answer (`--set`, `--answers`, prompt) → deployer defaults (`~/.config/opencult/defaults.toml`; keys are question ids, and `email` also fills any `type = "email"` question) → previous deploy (state) → template `default`. Interactive mode asks every visible question and shows that value as the suggestion; `--yes` takes it silently and fails on required questions with nothing to fall back on.
