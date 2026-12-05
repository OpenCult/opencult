# Positioning

## Category
- **Stated**: a catalog of free software.
- **What people actually compare it with**: AlternativeTo and awesome-selfhosted (to find tools), Coolify and Dokploy templates (to deploy them), Smithery and Glama (for MCP).
- **The category to own**: **the honest app store for free software**, one place to find a free tool and start using it, whether that means a URL, an install or a deploy.

## Map
- **Axis 1**: *Tells you about it* ← → *Gets you using it*
- **Axis 2**: *Free with a paid path nearby* ← → *Free, no catch*

AlternativeTo and selfh.st: they tell you about tools, with a paid path nearby (a partner slot, affiliates). awesome-selfhosted: tells you about tools, no catch. Coolify, Dokploy, Umbrel, Smithery: get you using things, with a paid path nearby (cloud, hardware, Arcade). F-Droid and Flathub: get you using things with no catch, but only for one platform. **The empty corner, "gets you using it, no catch, any kind of software", is where OpenCult sits.**

## Territory
- **The space**: free should mean free: no trial, no tier, no data grab, and you can check it.
- **The audience owned**: developers and tinkerers who have been burned by freemium and want to start using something in a minute.
- **The moat**: the charter, plus open manifests, plus showing review status publicly. A company with a paid tier can't copy that without giving up its paid tier. Hosted instances that keep nothing are cheap to run but slow to earn trust, and that trust builds up over time.

## Positioning statement
> For developers tired of freemium bait, OpenCult is the honest app store for free software: every tool can be used now on a free instance, installed, or run yourself, because every listing follows a public charter and every claim is either checked or labelled unchecked.

- **Internal**: OpenCult wins on trust and on time-to-first-use, never on catalog size.
- **Public**: Free tools, actually free. Use it now, install it, or run it yourself. We check the claims, and say so when we haven't.

## Proof points (true today, 2026-12-05)
- A public charter defines "free" and the data postures (docs/01-charter.md).
- An open manifest standard (opencult.toml) with a JSON Schema and validation in CI.
- The CLI is published on npm (with signed provenance), crates.io and Homebrew, built from public CI.
- An open registry: every listing is a public file, rebuilt into index.json on every push.
- Unreviewed listings are labelled "unreviewed" in the data itself (all 5 today).
- **Not true yet, so don't claim it**: hosted instances, reviewed listings, a website.

## What OpenCult refuses to be
- Not for people who want the biggest list. We will never compete on count.
- No sponsored placement, affiliate links or paid ranking, ever.
- No paid tier, trial or "Pro". If it costs money, it isn't listed.
- No pretending: no "verified" badge on something nobody checked.

## In one sentence
OpenCult is where you find free software that is actually free, and start using it in a minute: by URL, by install, or on your own server.
