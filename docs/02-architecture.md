# Architecture

## The one idea that keeps this simple

**Separate *what a thing is* (a listing) from *how you get it* (access methods).**

Umami is one listing. You can *use* it on a hosted instance, *deploy* it with Docker Compose, or *one-click* it to a cloud provider. VLC is one listing you *install* via brew/winget/flatpak/F-Droid. A JSON formatter is one listing you *open* in the browser. They all share the same catalog, reviews, and feature requests; only the `[[access]]` entries differ. See [`03-template-spec.md`](03-template-spec.md).

## Components

```
                ┌─────────────────────────────────────┐
                │  registry (git repo: OpenCult/registry)│
                │  listings/<id>/opencult.toml + files │
                └──────────────┬──────────────────────┘
                               │ CI: validate + build index.json
                               ▼
                ┌─────────────────────────────────────┐
                │  opencult-core (Rust crate)          │
                │  parse · validate · ask · resolve    │
                │  → DeployPlan (provider-neutral JSON) │
                └───┬───────────┬───────────┬─────────┘
          native    │     WASM  │     WASM  │  spec/JSON
                    ▼           ▼           ▼
             ┌──────────┐ ┌──────────┐ ┌──────────────────┐
             │ CLI      │ │ website  │ │ cloud providers  │
             │ opencult │ │ opencult │ │ "Deploy on X"    │
             └────┬─────┘ │ .org     │ │ buttons          │
                  │       └──────────┘ └──────────────────┘
          JSON over stdio
                  ▼
             ┌──────────┐
             │ desktop  │
             │ app      │
             │ (Tauri)  │
             └──────────┘
```

### 1. Registry (the "template repo")

A public git repo, the way Dokploy's `templates` repo works. Git is the database: adding a listing is a pull request, review is PR review, history is free.

```
listings/
  umami/
    opencult.toml        # manifest: listing + access + questions + requirements
    docker-compose.yml   # only for compose-based access
    logo.svg
```

CI on every PR: schema validation, charter checks (license detection, link checks), compose lint, and a build of `index.json` that the CLI, app and website consume. Hosting `index.json` on a CDN (or GitHub Pages) means the catalog itself costs nothing to serve.

The published registry is plain files, readable by anyone over HTTP:

```
https://opencult.github.io/registry/
  index.json                 every listing: metadata, access, and `files` (its file list)
  umami/opencult.toml        each listing's files, at <index dir>/<path>/<file>
  umami/docker-compose.yml
```

The CLI reads it this way (`opencult search`, `info`, `install`, and `deploy <id>`, which fetches the files), and so can anyone else. `--registry` or `OPENCULT_REGISTRY` points the CLI at another copy, such as a mirror or a local checkout.

### 2. `opencult-core` (Rust)

The only place manifest logic lives. It:

1. parses and validates `opencult.toml`
2. turns `[[questions]]` + `[requires.*]` into a single ordered question list (including auto-generated ones, e.g. "Use an existing Postgres? Paste its URL")
3. takes the answers and **resolves** a `DeployPlan`: services, images, env, volumes, domains, generated secrets, all variables expanded

It compiles natively for the CLI and to WASM for the website and the npm package. **Every surface resolves a template the same way because it's literally the same code.** That's what makes the provider API trustworthy: a provider's button produces exactly what `opencult deploy` would.

### 3. CLI: `opencult` (Rust)

```
opencult search <query>          # search the index
opencult info <id>               # listing details, badges, access methods
opencult install <id>            # desktop/CLI apps → dispatch to brew/winget/flatpak/apt/npx
opencult deploy <id> [--target local|dokploy|<provider>]   # asks questions, resolves plan, deploys
opencult plan <id> --answers a.json --json   # just print the DeployPlan
opencult export dokploy|coolify|compose <id> # a ready deployment for another platform
opencult init / validate         # for template authors
```

The CLI doesn't reimplement package managers. `install` maps an access method to the right native one (`brew install --cask`, `winget install`, `flatpak install`) and runs it. Each access entry is a few lines of TOML, not a packaging system.

Every command supports `--json`, which is the interface the desktop app uses.

#### The local target (`opencult deploy`)

Implemented. A deploy writes a directory (default `~/.local/share/opencult/deployments/<id>`):

| File | What |
|---|---|
| listing files | the compose file and anything else in the listing directory |
| `.env` | the plan's env plus dependency passwords (`0600`) |
| `compose.opencult.yml` | an override: a service per provisioned dependency (official image, healthcheck, volume), `127.0.0.1` port mappings, `depends_on: service_healthy` |
| `.opencult/state.json` | answers and generated values (`0600`), including the chosen local ports |
| `.opencult/plan.json` | the plan with secrets redacted |

Then it runs `docker compose -p opencult-<id> -f <compose> -f compose.opencult.yml up -d --wait`.

Two design points:
- **The template's compose file is never edited.** Dependencies are layered on with a Compose override, so the file a template author wrote is exactly what runs.
- **State is saved before anything starts.** If the first start fails after Postgres initialized its volume, the next attempt must use the same password, so it's already on disk.

### 4. Desktop app (Tauri)

Tauri, because the backend is Rust already. The app is a UI over the CLI:

- on launch, look for `opencult` on `PATH`; check `opencult --version --json` for compatibility
- if missing or too old, install a bundled copy into a user-local bin dir (no admin rights)
- run commands with `--json` and render the output; stream progress as JSON lines

Keeping the app a thin client means one implementation to test, and the CLI stays a first-class product rather than a side effect of the app.

### 5. Website: opencult.org

- Catalog (built from `index.json`), listing pages, badges
- Browser tools hosted directly (static → Cloudflare Pages / GitHub Pages, effectively free)
- Deploy wizard (core in WASM: questions run client-side, so answers like DB passwords never touch our servers)
- Reviews and comments (ours), **feature requests and bug reports mapped to the upstream project's GitHub issues/PRs** (theirs: we link and mirror status, we don't fork the conversation)
- Profiles and contributions (phase 5)

### 6. Providers

The pitch to cloud providers: read one registry, get the whole catalog as one-click deploys.

There's no OpenCult API to call. A provider reads the published registry (`index.json` and each listing's files, see §1) the same way the CLI does, and keeps everything else in its own flow.

**Integrating.** A provider gives us one endpoint that takes the registry URL and a listing id:

```
https://provider.example/deploy?registry=https://opencult.github.io/registry/index.json&listing=umami
```

The website links "Deploy on <provider>" to it ([spec/providers.md](../spec/providers.md) has the details). From there it's the provider's flow: it fetches the listing's files, asks the listing's questions in its own UI, and deploys. To resolve answers exactly like `opencult deploy` does, it can embed `opencult-core` (Rust, or WASM through `crates/opencult-wasm`) and let a template's `[requires.postgres]` bind to its managed Postgres.

For platforms that already import something, `opencult export dokploy|coolify|compose` turns a `DeployPlan` into a Dokploy import, a Coolify compose file plus `.env`, or a plain compose bundle.

### 7. Contributions, perks, bounties (later)

- Contribution ledger built from GitHub: merged PRs/reviews on listed projects and the registry
- Weight by *maintainer acceptance* (merged, not opened) to avoid Hacktoberfest-style spam
- Free contributions unlock perks (infra credits, coupons) and eligibility for paid bounties
- Profile page per contributor
