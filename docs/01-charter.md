# The OpenCult Charter

The whole project rests on one promise: **if it's on OpenCult, you can use it for free, and it doesn't take your data without asking.** Every rule below exists to keep that promise checkable, so a reviewer (or a CI job) can say yes or no without arguing about it.

## 1. Free means free

A listing qualifies only if the thing we point you to is fully usable at no cost.

- **Allowed:** free and open source software; free hosted instances (run by OpenCult or a third party) with no paid tier on that instance; free APIs/MCPs with fair-use rate limits that apply to everyone.
- **Not allowed:** freemium ("upgrade to unlock"), free trials, credit-card-required signups, features gated behind a paid plan *on the offering we list*.
- **Nuance: projects that also sell something.** Plenty of good OSS sells a hosted cloud (Umami, Plausible, Cal.com). That's fine: we list the free self-hosted version, not the paid cloud. What's *not* fine is a self-hosted version crippled so you buy the paid one. See open question Q2 on open-core.

## 2. Your data stays yours

Every listing declares a data posture, shown as a badge:

| Badge | Meaning |
|---|---|
| `no-data` | Collects nothing. Runs locally / in your browser / on your server. |
| `opt-in` | Collects only after explicit consent. Telemetry off by default. |
| `disclosed` | Collects operational data needed to run (e.g. a hosted account), states exactly what, never sells or shares it. |

Anything that collects data without saying so, or with telemetry on by default and no off switch, doesn't get a listing.

**Hosted instances** (an MCP URL, a browser tool, an API that OpenCult or a third party runs for anyone to use) also declare what they keep: `stateless`, `ephemeral` with a retention period, or `persistent`. We prefer stateless and ephemeral instances, and a hosted instance may not keep more than it declares. See "Hosted instances" in the template spec.

## 3. Open source

Self-hostable and installable listings must have source under an OSI-approved license. (Whether hosted-only free tools must also be OSS is open question Q1.)

## 4. Verifiable

Claims in a manifest (`license`, `data`, `cost`) are checked at review and can be challenged by anyone through an issue. A listing that breaks the charter later (adds a paywall, turns on tracking) gets flagged, then removed.
