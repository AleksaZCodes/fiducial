#!/usr/bin/env bash
#
# A freshly scaffolded axum service compiles and passes its own test, with the
# self-hosted adapters built in.
#
# The Rust tests read the template as text; only the compiler proves it works.
# It depends on the platform's own version, which is not published until the
# release that carries it, so this points `fiducial-adapters` at this checkout.
#
# Usage:
#
#   cargo build -p fiducial-cli --bin fid
#   scripts/verify-api-axum.sh
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fid="${FID:-$repo/target/debug/fid}"

[ -x "$fid" ] || { echo "no fid binary at $fid — cargo build -p fiducial-cli --bin fid" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "── api-axum ───────────────────────────────────────────────────────────"
cd "$work"
"$fid" new svc >/dev/null
cd svc
"$fid" add app axum --name server >/dev/null
cd apps/server
cat >> Cargo.toml <<PATCH

[patch.crates-io]
fiducial-adapters = { path = "$repo/crates/fiducial-adapters" }
fiducial-core = { path = "$repo/crates/fiducial-core" }
PATCH
cargo test
cargo clippy --all-targets -- -D warnings
echo "api-axum ok"
