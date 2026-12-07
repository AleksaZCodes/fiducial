# A protocol field may be a fixed-length array of a scalar

**Date:** 2026-12-07
**Status:** accepted; built (0.46.0)
**Supersedes:** nothing

---

## Context

`protocol.toml` described a payload as one `kind` byte and then scalar fields. A
message that carries a row of equal values (one reading per channel, the
thresholds of a controller, a table of samples) had to declare forty fields
named `v0` … `v39`, and the Rust and TypeScript sides were generated field by
field. A product whose message is generic over a table of points or parameters
cannot name its fields at all: the table is what is declared, and its length is
a derived number.

The layout is the fact the pipeline exists to hold (`protocol.rs`, case H9).
Forty hand-named fields repeat that fact forty times.

## Decision

A field takes `count = N`. It is `N` values of `type`, laid out one after another
in the payload, little-endian like every scalar.

| Side | Gets |
|---|---|
| Rust | `pub field: [T; N]`; `encode` and `decode` walk it with a stride of the scalar's size; no allocation, no `unsafe`, no `unwrap` |
| TypeScript | `field: number[]`; `decode` builds an array of length `N`; `encode` throws `RangeError` for any other length |
| `<message>Values` | an array field with a `scale` maps every element |

`derive` refuses `count = 0`, a message longer than a frame's payload
(`fiducial_protocol::MAX_PAYLOAD`), and a `[[band]]` on an array (a band names
one value).

## Why not the alternatives

- **Variable length with a prefix.** A length that varies makes `LEN` a function
  of the data. Fixed layout keeps the one-byte-offset table that firmware and
  page both read, and `decode` can refuse on `len != LEN`.
- **A separate `array` type or syntax.** The type names what one element is;
  `count` is the only new word.
- **Nested arrays or structs.** Not needed by any product so far, and each
  would multiply the layout rules on both sides.

## Consequences

`LEN` and every offset after an array grow by `N × size`. A product that
declares the array's `count` from a derived table gets a payload that follows
the table.

## What this deliberately does not do

No variable length, no arrays of arrays, no array of `f32` bands, no per-element
units or names.
