# Provider integration, v0

A provider turns OpenCult listings into one-click deploys on its own platform. OpenCult has no API for this and no account to create. You read the published registry, and you give us one URL.

## 1. Read the registry

The registry is static files on GitHub Pages, served with `Access-Control-Allow-Origin: *`, so a browser can fetch them as well as a server.

```
https://opencult.github.io/registry/index.json
```

`index.json` has a `schema` string and a `listings` array. Each entry carries the catalog fields (`id`, `name`, `tagline`, `license`, `categories`, `access`, ...) plus two that point at the files:

```json
{ "id": "umami", "path": "umami", "files": ["docker-compose.yml", "opencult.toml"] }
```

A listing's files live next to the index, at `<index directory>/<path>/<file>`:

```
https://opencult.github.io/registry/umami/opencult.toml
https://opencult.github.io/registry/umami/docker-compose.yml
```

Resolve them against the index URL you were given, not against a hard-coded host, so a mirror or a fork of the registry works unchanged. Reject a `path` or file name containing `..` or starting with `/`.

Listings you can deploy have an `access` entry with `type = "compose"`. `opencult.toml` is documented in [docs/03-template-spec.md](../docs/03-template-spec.md) and described by [opencult.schema.json](opencult.schema.json).

## 2. Give us an endpoint

Send a pull request adding your platform to [`site/src/lib/providers.ts`](../site/src/lib/providers.ts):

```ts
{ name: 'Example Cloud', endpoint: 'https://example.cloud/opencult/deploy' }
```

Every deployable listing on opencult.org then shows "Deploy on Example Cloud", linking to:

```
https://example.cloud/opencult/deploy?registry=https%3A%2F%2Fopencult.github.io%2Fregistry%2Findex.json&listing=umami
```

| Parameter | Meaning |
| --- | --- |
| `registry` | URL of the `index.json` to read. Today it's always the one above; treat it as input anyway. |
| `listing` | The listing's `id` in that index. |

What happens after the click is up to you: sign-in, plans, region, billing. Your endpoint must use HTTPS and must reach a page that names the listing it is about to deploy. Unknown parameters are reserved for later versions, so ignore them.

## 3. Ask the listing's questions

Each listing declares typed questions (domain, admin email, toggles, generated secrets) and dependencies such as Postgres. Two ways to handle them:

- **Run opencult-core.** It's the same code the CLI and the website use, so answers are validated and secrets generated identically. In Rust, depend on `opencult-core` and call `resolve::resolve` with a `Host` for your platform. In a browser or in Node, use `crates/opencult-wasm`: `step(manifest, inputs)` returns the next question to ask, or the finished `DeployPlan` (see its module docs). `site/src/components/DeployWizard.tsx` is a working client.
- **Read the manifest yourself.** That's fine for a first version. Use each question's `default` and honor `required`.

A `[requires.<name>]` dependency in `provision` mode is yours to satisfy, for example with your managed Postgres. The template's `bind` section says which env vars get the connection details.

## 4. Or take an export

If your platform already imports Dokploy templates, Coolify compose files or plain Docker Compose, `opencult export dokploy|coolify|compose <id>` writes one ready deployment in that format, answers resolved. It's meant for one person deploying once: it contains real secrets, so don't publish its output as a template.

## Versioning

This is v0. A change that would break an integration gets a new version of this document and a new `schema` value in `index.json`, and v0 links keep working.
