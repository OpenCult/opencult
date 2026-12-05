<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/assets/logo/lockup-white.svg">
    <img src="brand/assets/logo/lockup.svg" alt="OpenCult" width="304" height="64">
  </picture>
</h1>

**Free tools, actually free.** [opencult.org](https://opencult.org) · [github.com/OpenCult](https://github.com/OpenCult)

## Install the CLI

```sh
npx opencult                         # run it without installing
brew install opencult/tap/opencult   # macOS and Linux
cargo install opencult               # from source
```

Or download a binary for macOS, Linux or Windows from [releases](https://github.com/OpenCult/opencult/releases).

```sh
opencult search analytics            # find listings (--kind mcp|app|cli|skill|self-host|online)
opencult info umami                  # what it is, license, data posture, how to get it
opencult install hushboard           # apps and CLIs: uses Homebrew, winget, Flatpak, npm, uv or Cargo
opencult deploy umami                # self-host with Docker Compose; asks its questions first
opencult export dokploy umami        # or coolify, or compose: a ready deployment for that platform
```

OpenCult is a catalog, installer and deploy standard for open source software that is free to use — not freemium, not "free trial", not "free if we can sell your data".

A listing can be anything people use:

| Kind | Examples of how you get it |
|---|---|
| Browser tool | Click and use it on opencult.org or a partner host |
| Hosted service | A free instance run by OpenCult or by a provider giving it away |
| Self-hosted service | Docker Compose, one-click deploy to a cloud provider |
| Desktop / mobile app | macOS, Windows, Linux, Android packages |
| Developer tool | CLI, API, MCP server, agent skill |

## Where to start

- [`docs/01-charter.md`](docs/01-charter.md): what "free" means here, and what gets a listing rejected
- [`docs/02-architecture.md`](docs/02-architecture.md): the pieces (registry, core, CLI, app, website, provider API) and how they connect
- [`docs/03-template-spec.md`](docs/03-template-spec.md): the `opencult.toml` manifest: listings, questions, requirements, deploy plans
- [`docs/04-roadmap.md`](docs/04-roadmap.md): build order, and what we're putting off on purpose
- [`docs/05-open-questions.md`](docs/05-open-questions.md): decisions still to make
- [`spec/examples/`](spec/examples/): example manifests
- [`packages/npm/`](packages/npm/): the `opencult` npm launcher (installs the right binary for your platform)
- [`brand/`](brand/): brand strategy, voice and the skull identity ([system sheet](brand/system.html))

## Repository layout

```
crates/opencult-core/   Rust library: manifest types, validation, conditions, generators (→ native + WASM)
crates/opencult/        the `opencult` CLI
spec/                   opencult.schema.json (generated) + example manifests
docs/                   charter, architecture, spec, roadmap, open questions
packages/npm/           the `opencult` npm package
site/                   opencult.org (Astro + shadcn/ui), built from the registry index
brand/                  brand strategy, voice and the skull identity
```

## Try it

```sh
cargo run -- validate spec/examples      # check manifests (a file, a listing dir, or a whole registry)
cargo run -- schema                      # print the JSON Schema for opencult.toml
cargo run -- plan spec/examples/umami    # ask the questions, print the deploy plan
cargo run -- plan spec/examples/umami --set domain=a.example.com --state umami.state.json --yes
cargo run -- deploy spec/examples/umami  # run it locally with Docker Compose (add --dry-run to only write files)
cargo run -- down umami                  # stop it (data kept; --volumes deletes it)
cargo test
```

Editors with TOML schema support (e.g. Taplo / "Even Better TOML") pick up the `#:schema` line at the top of each example for autocomplete.

## Names

| Where | Name | Status (checked 2026-12-05) |
|---|---|---|
| Domain | opencult.org | owned |
| GitHub | `OpenCult` org | owned, 0 repos |
| npm | `opencult` | **available**, placeholder ready in `packages/npm` |
| npm | `oc` | taken (OpenComponents, v0.50.x) |
| npm | `@opencult` scope | unknown: create the org on npmjs.com to claim it |
| crates.io | `opencult` | **available** |
| CLI binary | `opencult` | `oc` would collide with OpenShift's `oc` CLI |
