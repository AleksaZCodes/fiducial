---
"@fiducial/cli": minor
---

When no `fid` is on `PATH` and `FID_BIN` is unset, the shim downloads the prebuilt
Linux x86-64 binary for the version the product gates with. It reads that version
from `FID_VERSION` or from the `FID_VERSION:` line of `.github/workflows/ci.yml`,
verifies the release's SHA-256, and caches the binary. `pnpm exec fid` then
works on a machine with no Rust toolchain.
