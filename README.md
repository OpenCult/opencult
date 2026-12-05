<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/assets/logo/lockup-white.svg">
    <img src="brand/assets/logo/lockup.svg" alt="OpenCult" width="304" height="64">
  </picture>
</h1>

The `opencult` command-line tool and the [opencult.org](https://opencult.org) website: find open source software that costs nothing to use, then install it or run it on your own server.

[![CI](https://github.com/OpenCult/opencult/actions/workflows/ci.yml/badge.svg)](https://github.com/OpenCult/opencult/actions/workflows/ci.yml)
[![npm](https://img.shields.io/npm/v/opencult)](https://www.npmjs.com/package/opencult)
[![crates.io](https://img.shields.io/crates/v/opencult)](https://crates.io/crates/opencult)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

None of the listed tools has a trial period or a paid tier. Each listing says how to get the tool (in your browser, as an app, or on your own server), what license it uses and what data it collects. If nobody has checked a listing's data practices yet, the listing says so.

## Install

```sh
npx opencult                         # run it without installing (needs Node.js)
brew install opencult/tap/opencult   # macOS and Linux
cargo install opencult               # build from source (needs Rust)
```

Binaries for macOS, Linux and Windows are on the [releases](https://github.com/OpenCult/opencult/releases) page.

## Usage

Find a tool and read about it:

```sh
opencult search pdf                  # search names, descriptions and categories
opencult search --kind online        # only tools you can use in a browser (also app, cli, mcp, skill, self-host)
opencult info umami                  # license, data practices, and every way to get it
```

Install an app or command-line tool. OpenCult uses the package manager you already have (Homebrew, winget, Flatpak, npm, uv or Cargo):

```sh
opencult install hushboard
```

Run a web app on your own server with Docker Compose. `deploy` asks for the settings it needs (such as the domain), creates passwords and keys, starts the app and its database, and waits until they are running:

```sh
opencult deploy umami
opencult down umami                  # stop it; the data is kept
```

To deploy with Dokploy or Coolify instead, `export` writes the files to import there:

```sh
opencult export dokploy umami        # also: coolify, compose
```

Run `opencult --help` or `opencult <command> --help` for every option. The website has the same deploy questions on each self-hostable tool's "Deploy" page.

## Browser tools

OpenCult hosts copies of these open source tools. They run in your browser, and the files you open stay on your computer.

| Tool | What it does |
| --- | --- |
| [BentoPDF](https://bentopdf.opencult.org) | Merge, split, compress and convert PDFs |
| [Squoosh](https://squoosh.opencult.org) | Compress, convert and resize images |
| [miniPaint](https://minipaint.opencult.org) | Crop, resize and edit images |
| [Inpaint-web](https://inpaint-web.opencult.org) | Remove a watermark or object from an image by painting over it |
| [Reframe](https://reframe.opencult.org) | Trim, crop, resize and convert videos |
| [compress.lol](https://compresslol.opencult.org) | Shrink a video to fit Discord, WhatsApp or email |
| [CyberChef](https://cyberchef.opencult.org) | Encode, decode, encrypt and analyse data |
| [IT Tools](https://it-tools.opencult.org) | UUIDs, hashes, JSON and YAML formatters, and other developer tools |

The copies are built without the analytics that some of the official sites load. [OpenCult/hosted](https://github.com/OpenCult/hosted) has the details.

## What qualifies for a listing

The [charter](docs/01-charter.md) sets the rules. A tool must be fully usable at no cost, and its source must be under an OSI-approved license, so anyone can run it if a host shuts down or starts charging. Each listing states what data the tool collects:

| Label | Meaning |
| --- | --- |
| `no-data` | Collects nothing |
| `opt-in` | Collects data only after you agree |
| `disclosed` | Keeps only the data it needs to run, says exactly what, and never sells or shares it |

Anyone can challenge a listing by opening an issue. A tool that adds a paywall or starts tracking people is flagged, then removed.

## Documentation

- [Charter](docs/01-charter.md): what "free" means and what gets a listing rejected
- [Manifest format](docs/03-template-spec.md): the `opencult.toml` file each listing has
- [Provider integration](spec/providers.md): how a hosting company adds a "Deploy on" button for listings
- [Architecture](docs/02-architecture.md) and [roadmap](docs/04-roadmap.md)

## Contributing

To add or correct a tool, open a pull request in [OpenCult/registry](https://github.com/OpenCult/registry). To report a bug in the CLI or the website, [open an issue](https://github.com/OpenCult/opencult/issues). To work on the code, see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
