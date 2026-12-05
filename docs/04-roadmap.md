# Roadmap

The temptation is to build everything (app store, CLI, provider API, bounties, job board) at once. The order below gets something useful live at every step, and each phase is the foundation for the next.

## Phase 0: Lock it down (this week)
- [x] Publish `opencult` to npm
- [x] Create the `@opencult` org on npmjs.com
- [x] Claim `opencult` and `opencult-core` on crates.io with the real CLI
- [x] Agree on the charter (`01-charter.md`) and answer the open questions (Q6, bounty funding, waits for phase 5)

## Phase 1: Spec + registry + catalog site
- [x] Registry layout, validation CI and index publishing (GitHub Pages), Dokploy import script; first 5 compose listings (all `unreviewed`)
- [x] Publish `OpenCult/registry`
- [x] Grow to 15–25 listings across kinds (web, compose, desktop, MCP); review data practices of the hand-written ones
- [x] JSON Schema for `opencult.toml` (generated from the Rust types) + CI validation
- [x] Static opencult.org catalog generated from `index.json`
- **Done when:** someone can browse the catalog and follow an access method by hand.

## Phase 2: Core + CLI
- [x] `opencult-core` crate: parse, validate, `when` conditions, question visibility, generator/reference syntax
- [x] `opencult-core`: answer resolution (precedence chain), generators, dependency questions, state, `DeployPlan`
- [x] `opencult` CLI: `validate`, `schema`, `plan` (interactive or `--yes`, `--set`, `--answers`, `--state`)
- [x] `opencult deploy` (local): compose + `.env` + dependency services via a Compose override, `docker compose up --wait`; `opencult down`
- [x] Real `deploy` end to end in CI (Umami + Postgres, heartbeat, redeploy, teardown)
- [x] `opencult` CLI: `search`, `info`, `install`; `deploy`/`plan` by listing id; listing files published next to `index.json`
- [x] `jwt` generator
- [x] Release workflow: binaries for 5 platforms, GitHub release, crates.io + npm via trusted publishing (npm with provenance), Homebrew tap
- [x] First tagged releases (v0.1.0, v0.1.1: first fully automated; v0.1.2: search, info, install, export, deploy by id)
- [x] `opencult import dokploy` and `opencult index`

## Phase 3: Hosted tools + community
- [x] Host browser tools: 8 tools at `<tool>.opencult.org`, built from pinned upstream sources without analytics ([OpenCult/hosted](https://github.com/OpenCult/hosted))
- [ ] Run a few free hosted instances (on infra you already have, e.g. Dokploy VPS)
- [ ] Reviews/comments (GitHub login)
- [x] Feature requests and bug reports linked to the upstream project's issue tracker (GitHub, GitLab, Codeberg)

## Phase 4: App + providers
- [ ] Tauri desktop app over `opencult --json`
- [x] Core → WASM (`crates/opencult-wasm`); deploy wizard on the website (`/tools/<id>/deploy/`)
- [x] Provider spec v0 ([spec/providers.md](../spec/providers.md)): read the registry; providers give us a deploy endpoint
- [ ] One launch partner
- [x] Dokploy/Coolify exporters: `opencult export dokploy|coolify|compose`

## Phase 5: Contributors
- [ ] Profiles from GitHub contribution data
- [ ] Perks for free contributions → eligibility for paid bounties
- [ ] (Later) job board

## Deliberately postponed
- Our own package format / build farm (use brew/winget/flatpak instead)
- Accounts on day one (GitHub OAuth when reviews ship)
- Payments of any kind until phase 5
