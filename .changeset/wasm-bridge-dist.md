---
"@fiducial/wasm-bridge": patch
---

Ship compiled `dist/` (JavaScript + `.d.ts`) through `exports`, instead of pointing
`main` and `types` at TypeScript source. Before this, the package worked only for a
consumer whose toolchain compiled `node_modules`. The package is still types only:
the wasm module itself is built with `wasm-pack` from `fiducial-wasm`.
