# Working on OpenCult

This repository holds the `opencult` CLI, the Rust library behind it, the opencult.org website and the design documents. The listings themselves are in [OpenCult/registry](https://github.com/OpenCult/registry), and the browser tools hosted at `<tool>.opencult.org` are built by [OpenCult/hosted](https://github.com/OpenCult/hosted).

## Layout

```
crates/opencult-core/   Rust library: manifest types, validation, conditions, generators, deploy plans
crates/opencult/        the `opencult` CLI
crates/opencult-wasm/   opencult-core compiled to WebAssembly, used by the website's deploy pages
spec/                   opencult.schema.json (generated), example manifests, provider spec
docs/                   charter, architecture, manifest spec, roadmap, open questions
packages/npm/           the `opencult` npm package (installs the right binary for your platform)
site/                   opencult.org (Astro), built from the registry index
brand/                  brand strategy, voice and the skull identity
```

## Build and test

```sh
cargo test
cargo run -- validate spec/examples      # check manifests: a file, a listing folder, or a whole registry
cargo run -- schema                      # print the JSON Schema for opencult.toml
cargo run -- plan spec/examples/umami    # ask the questions, print the deploy plan
cargo run -- plan spec/examples/umami --set domain=a.example.com --state umami.state.json --yes
cargo run -- deploy spec/examples/umami  # run it with Docker Compose (--dry-run only writes the files)
cargo run -- down umami                  # stop it (--volumes also deletes the data)
```

Editors with TOML schema support, such as Taplo or "Even Better TOML", read the `#:schema` line at the top of each example and offer completion.

## Website

```sh
cd site
npm ci
bash scripts/build-wasm.sh               # builds opencult-wasm into public/wasm (needs the wasm32 target and wasm-bindgen)
npm run dev
```

## Design documents

- [docs/01-charter.md](docs/01-charter.md): what "free" means, and what gets a listing rejected
- [docs/02-architecture.md](docs/02-architecture.md): the parts (registry, core, CLI, website, provider API) and how they connect
- [docs/03-template-spec.md](docs/03-template-spec.md): the `opencult.toml` manifest
- [docs/04-roadmap.md](docs/04-roadmap.md): build order, and what is postponed on purpose
- [docs/05-open-questions.md](docs/05-open-questions.md): decisions still to make
- [spec/providers.md](spec/providers.md): how hosting providers add a "Deploy on X" button
