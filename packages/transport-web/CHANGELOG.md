# @fiducial/transport-web

## 0.3.0

### Minor Changes

- 8bdf472: **Breaking: wire version 2.** Frames end in a 4-byte CRC-32/ISO-HDLC instead of an
  8-bit XOR fold, which matches `fiducial-protocol` and the firmware since the
  protocol work in #23. `crc8` is replaced by `crc32`, and `encodedLen(n)` is now
  `n + 7`. The 0.2.0 package spoke wire v1 and cannot talk to current firmware.

## 0.2.0

### Minor Changes

- 40b2124: Phase 13: `@fiducial/transport-web` — Web Serial, WebUSB, and BLE transports speaking the Fiducial frame protocol.
  
  Exports a shared `Transport` interface and three browser implementations:
  - `WebSerialTransport` — Chrome/Edge Web Serial API
  - `WebUsbTransport` — Chrome/Edge WebUSB API
  - `BleTransport` — Chrome/Edge Web Bluetooth API
  
  All three encode with the same `encode()`/`FrameDecoder` codec as the Rust `fiducial-protocol` crate, ensuring byte-exact compatibility with firmware. Codec includes `crc8`, `encode`, `encodedLen`, and `FrameDecoder` (24 tests; green).
