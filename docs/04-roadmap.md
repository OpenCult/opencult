# Roadmap

The temptation is to build everything (app store, CLI, provider API, bounties, job board) at once. The order below gets something useful live at every step, and each phase is the foundation for the next.

## Phase 0: Lock it down (this week)
- [ ] Publish `opencult` placeholder to npm (`packages/npm`)
- [ ] Create the `@opencult` org on npmjs.com (free for public packages)
- [ ] Claim `opencult` on crates.io with the first real CLI skeleton (phase 2), not a placeholder: crates.io frowns on squatting
- [ ] Agree on the charter (`01-charter.md`) and answer the open questions

## Phase 1: Spec + registry + catalog site
- [ ] `OpenCult/registry` repo with `listings/`, 15–25 hand-picked listings across kinds (web, compose, desktop, MCP)
- [x] JSON Schema for `opencult.toml` (generated from the Rust types) + CI validation
- [ ] Static opencult.org catalog generated from `index.json`
- **Done when:** someone can browse the catalog and follow an access method by hand.

## Phase 2: Core + CLI
- [x] `opencult-core` crate: parse, validate, `when` conditions, question visibility, generator/reference syntax
- [x] `opencult-core`: answer resolution (precedence chain), generators, dependency questions, state, `DeployPlan`
- [x] `opencult` CLI: `validate`, `schema`, `plan` (interactive or `--yes`, `--set`, `--answers`, `--state`)
- [x] `opencult deploy` (local): compose + `.env` + dependency services via a Compose override, `docker compose up --wait`; `opencult down`
- [ ] Run a real `deploy` end to end in CI (needs a Docker daemon)
- [ ] `opencult` CLI: `search`, `info`, `install`
- [ ] `jwt` generator
- [ ] Distribute: GitHub Releases, Homebrew tap, npm (`npx opencult`, binaries via optionalDependencies, like esbuild/biome)
- [ ] Dokploy import script for existing blueprints

## Phase 3: Hosted tools + community
- [ ] Host browser tools on tools.opencult.org
- [ ] Run a few free hosted instances (on infra you already have, e.g. Dokploy VPS)
- [ ] Reviews/comments; feature requests linked to upstream GitHub issues

## Phase 4: App + providers
- [ ] Tauri desktop app over `opencult --json`
- [ ] Core → WASM; deploy wizard on the website
- [ ] Provider spec v0 + one launch partner; Dokploy/Coolify exporters

## Phase 5: Contributors
- [ ] Profiles from GitHub contribution data
- [ ] Perks for free contributions → eligibility for paid bounties
- [ ] (Later) job board

## Deliberately postponed
- Our own package format / build farm (use brew/winget/flatpak instead)
- Accounts on day one (GitHub OAuth when reviews ship)
- Payments of any kind until phase 5
