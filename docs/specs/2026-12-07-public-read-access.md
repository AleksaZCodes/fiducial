# Public read access

**Status:** shipped in 0.50.0.

## Problem

`can()` refuses an anonymous principal outright. That is correct and stays: an
unprovisioned device must not authenticate as "device zero". But a product
also has pages anyone may open, such as a status board or a published
catalogue, and with only `can()` each product wrote its own `if (!user) …`
exception, in its own words, at each level.

## Decision

Declare it once, in `fiducial.toml`:

```toml
[access]
public_read = ["status_board", "catalog:read"]
```

`fiducial-identity` gets `AccessPolicy { public_read }` and `authorize()`
beside `can()`. `can()` and `explain()` are unchanged.

| Caller | Action | Result |
|---|---|---|
| not identified | not a read | denied, `anonymous_write` (before anything else) |
| not identified | read, name listed | allowed, `public_read` |
| not identified | read, name not listed | denied, `not_identified` |
| identified | any | `explain()`; a listed name only rescues a *denied read* |

A listing never widens write or admin for anyone, and never weakens a grant.

## Config

Entries are `"name"` or `"name:read"`. Names are lowercase snake_case and
unique. Any other suffix (`:write`, `:admin`) fails derive naming the entry:
public write is not a policy to declare by accident.

## Derived

`identity.generated.ts` gets `publicRead` and `accessPolicy`; a Rust
`PUBLIC_READ` / `ACCESS_POLICY` is written when the identity pipeline declares
an `.rs` output. Nothing is written for a product with no `[access]`, so
existing products derive byte-identically (the address golden holds).

## Conformance

`docs/identity/access-vectors.json` is generated from the Rust crate
(`FIDUCIAL_WRITE_VECTORS=1 cargo test -p fiducial-identity --test
access_vectors`) and replayed by the TypeScript suite: five principals (including
the all-zero sentinel) × two names × three actions.

## Not done

Per-resource-instance public reads (one named page, not a kind), and public
read for firmware over the wire, which has no anonymous principal to ask.
