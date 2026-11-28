# The workbench follows the platform's own shapes

**Date:** 2026-11-28
**Status:** accepted
**Supersedes:** nothing (amends the phase plan in `2026-11-28-declaration-is-the-only-crossing.md`; its decision stands)

---

## Context

The brief was written without the repository in front of it. Phase 1 was built
to the brief and then read against the codebase. Where they differ:

| The brief assumed | The repository has | Effect |
|---|---|---|
| A standalone tool with its own flags and constants | Capabilities installed by `fid add capability`, a `fiducial.toml` block per declaration, pipelines gated by `fid derive --check`, `fid doctor`, `fid dash` | Phase 1 shipped commands and a crate but no capability, no `[declare]` block, no derive gate. Paths (`declared/`, `declarations/…`) are constants. |
| A new local web editor bound to 127.0.0.1 | `fid studio`: a loopback, per-run-token server and a Vite/React workbench with forms, a text editor and a preview pane | A second server would duplicate the token, loopback and origin rules that Studio already tests. The editor should be a Studio pane, not a new server. |
| "Adapters" for frameworks, and a request transport | `[adapters]` names vendor contracts (`email`, `botProtection`, `storage`, `ai`), each with a working `none`; frameworks are scoped templates (`for/web-svelte/…`) | Request email/webhook is the `email` contract; rate limiting and honeypot are `botProtection`. Svelte and Astro components are scoped templates, tested like the others. Phase 1 left them as untested one-liners. |
| Media goes straight to a CDN | `media/` staging, `pnpm media:push`, and the `storage` contract (r2, supabase) | Push must refuse anything not declared; declared assets should upload through `storage`, not beside it. |
| Agent safety is a rules file plus deny rules | `[guard]` rules and the `fid guard-check` PreToolUse hook, which tokenises Bash | A deny rule list cannot see `cat`, `cp` or a pipe. The guard can. Session paths belong in a guard rule as well. |
| Serbian script handling is new | `2026-11-01-technical-text-transliteration.md`: lossless word transliteration that keeps units, identifiers and mixed tokens Latin, with a `--check` for mixed-script words | Phase 3's transliteration is that rule, extended to Latin-to-Cyrillic before translation and back after; it is not a new design. |
| ML engines in a worker package | External capabilities (`--from`), `requires_tools`, a `none` that fails rather than fabricates (as `ai` does) | Engines are a capability whose `none` refuses, never a fabricated OCR result. |

## Decision

Amend the order and the shape, not the principles.

1. **Phase 1b (next), make phase 1 native.** An `assets` capability: a
   `[assets]` block (declared dir, public key path, base URL, storage policy),
   a pipeline that verifies `declared/` and derives `assets.manifest.json`, a
   `SKILL.md`, and `fid doctor` and `fid dash` checks. Svelte and Astro
   components as scoped templates. `media:push` and the CMS image pickers refuse
   undeclared files. A `[guard]` rule that blocks Bash touching session paths.
   Version bump and release through the normal lockstep.
2. **Phase 2, workbench core, served by `fid`.** Import, block editing,
   variants, personal exports and template previews run behind the contract's token
   and loopback server. The request flow uses the `email` and `botProtection`
   contracts. A webhook is a second `email`-shaped vendor, not a new mechanism.
3. **Phase 3, engines as an optional capability** behind interfaces with a
   refusing `none`; transliteration reuses `@fiducial/i18n`'s rule. The Serbian
   test set and thresholds are agreed before an engine is made the default.
4. **Phase 4, illustration briefs**, unchanged.

## Why not the alternatives

- **Leave phase 1 as a standalone crate and CLI.** It works, but a product
  could not install, configure, doctor or gate it like everything else, which is
  the drift this platform exists to remove.
- **Build the editor first, as brief.** It would add a server whose security
  rules duplicate the contract server's.

## Consequences

Phase 1b is real work that the brief did not list. Phase 2 gets smaller because
Studio exists. Nothing already built is thrown away: the crate becomes the
capability's engine.

## What this deliberately does not do

It does not change the principles, the dispositions, the declaration order or
the signature format. It does not move any decision about originals.
