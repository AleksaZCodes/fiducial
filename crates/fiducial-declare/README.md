# fiducial-declare

**The one-way gate between a private document workbench and production.**

Part of the [Fiducial](https://github.com/AleksaZCodes/fiducial) platform —
*declare each fact once, derive every artifact from it.*

---

## What this is

Original documents exist only inside a one-shot local session on the owner's
machine and are wiped when it ends. They never reach Git, the CMS, a server or
an AI. The only way anything crosses to production is **declaration**: public
artifacts built from approved data, scanned, confirmed by the owner and signed.

| Module | Owns |
|---|---|
| `session` | a private (`0700`) workspace outside the repository, wiped on finish, drop, expiry and at the next start after a crash; refused inside a build, CI job or package script |
| `patterns` | the protected-pattern scan: Serbian JMBG, machine-readable zones, dates of birth, street addresses |
| `gate` | check, scan, confirm, sign, in that order; refuses a private document, a protected pattern, text of a block that is not approved, embedded picture metadata and a wrong confirmation |
| `manifest` | the signed manifest, Ed25519 over its exact bytes, and verification of a declaration directory |
| `keys` | where the signing key lives: the OS keychain through `secret-tool` or `security`, with the secret on standard input |
| `repo` | the guard: session paths in the tree, unsigned or tampered assets under `declared/` |
| `agents` | the rules `fid workbench setup` writes: agent instructions, deny rules, ignore files, the pre-commit hook |
| `leak` | a scanner for planted canaries, used by the tests that prove nothing outlives a session |

## What it will not do

It makes no network call: no network crate is a dependency and a test reads the
source for one. It does not run OCR, translation or detection; those belong to a
separate worker package. Its errors and its CLI output carry ids, counts and
states, never document text.

The decision and its reasons: `docs/specs/2026-11-28-declaration-is-the-only-crossing.md`.
What an agent may run and must never read: `docs/notebook/workbench.md`.
