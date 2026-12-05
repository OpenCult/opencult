<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/assets/logo/lockup-white.svg">
    <img src="brand/assets/logo/lockup.svg" alt="OpenCult" width="304" height="64">
  </picture>
</h1>

**Free tools, actually free.** [opencult.org](https://opencult.org)

OpenCult lists open source software that costs nothing to use. None of the listed tools has a trial period or a paid tier. Every listing tells you how to get the tool (open it in your browser, install it, or run it on your own server) and what data it collects. If we haven't checked a listing yet, its page says so.

## Use a tool now

These run in your browser. The files you open stay on your computer.

| For | Tool |
| --- | --- |
| PDFs | [BentoPDF](https://bentopdf.opencult.org): merge, split, compress and convert PDFs |
| Images | [Squoosh](https://squoosh.opencult.org): compress, convert and resize |
| | [miniPaint](https://minipaint.opencult.org): crop, resize and edit |
| | [Inpaint-web](https://inpaint-web.opencult.org): paint over a watermark or object to remove it |
| Video | [Reframe](https://reframe.opencult.org): trim, crop, resize and convert |
| | [compress.lol](https://compresslol.opencult.org): shrink a video to fit Discord, WhatsApp or email |
| Text and data | [CyberChef](https://cyberchef.opencult.org): encode, decode, encrypt and analyse |
| | [IT Tools](https://it-tools.opencult.org): UUIDs, hashes, JSON and YAML formatters, and more |

We build these copies from each project's own source and leave out the analytics that some of the official sites load. [OpenCult/hosted](https://github.com/OpenCult/hosted) has the build scripts.

The rest of the catalog is on [opencult.org](https://opencult.org): apps you can run on your own server, desktop apps, command-line tools and MCP servers.

## Install the CLI

```sh
npx opencult                         # run it without installing
brew install opencult/tap/opencult   # macOS and Linux
cargo install opencult               # from source
```

Or download a binary for macOS, Linux or Windows from [releases](https://github.com/OpenCult/opencult/releases).

```sh
opencult search pdf                  # find tools (add --kind online|app|cli|mcp|skill|self-host)
opencult info umami                  # what it is, its license, what data it collects, how to get it
opencult install hushboard           # apps and CLIs, through Homebrew, winget, Flatpak, npm, uv or Cargo
```

## Run a tool on your own server

```sh
opencult deploy umami                # asks for a domain, creates the passwords, starts it with Docker Compose
opencult down umami                  # stops it and keeps the data
opencult export dokploy umami        # or coolify, or compose: files to import into that platform
```

You can also do this from the website. Each self-hostable tool has a "Deploy" page that asks the same questions in your browser and gives you the command and the `.env` file.

## What "free" means here

The [charter](docs/01-charter.md) sets the rules. A tool is listed only if it is fully usable at no cost and its source is under an OSI-approved license, so anyone can run it if a host disappears or starts charging. Each listing states what data the tool collects:

| Label | Meaning |
| --- | --- |
| `no-data` | Collects nothing |
| `opt-in` | Collects only after you agree |
| `disclosed` | Keeps only what it needs to run, says exactly what, and never sells or shares it |

Anyone can challenge a listing by opening an issue. A tool that adds a paywall or turns on tracking is flagged, then removed.

## Add or fix a listing

Listings live in [OpenCult/registry](https://github.com/OpenCult/registry): one folder per tool with an `opencult.toml` file. Open a pull request there. The file format is described in [docs/03-template-spec.md](docs/03-template-spec.md).

## Work on OpenCult

[CONTRIBUTING.md](CONTRIBUTING.md) covers the code layout, building and testing, and the design documents.

## License

MIT
