# opencult

The **OpenCult CLI**: discover, install and deploy free, open source tools.

```sh
npx opencult --help
npx opencult deploy ./my-listing        # run a listing locally with Docker Compose
```

This package is a small launcher. npm installs the prebuilt binary for your platform (`@opencult/cli-<os>-<arch>`) next to it, and the launcher runs it. Supported: macOS (arm64, x64), Linux (arm64, x64), Windows (x64).

Other ways to install: `brew install opencult/tap/opencult`, `cargo install opencult`, or a binary from [GitHub Releases](https://github.com/OpenCult/opencult/releases).

- Website: https://opencult.org
- Source: https://github.com/OpenCult/opencult
