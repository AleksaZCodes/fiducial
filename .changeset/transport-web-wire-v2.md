---
"@fiducial/transport-web": minor
---

**Breaking: wire version 2.** Frames end in a 4-byte CRC-32/ISO-HDLC instead of an
8-bit XOR fold, which matches `fiducial-protocol` and the firmware since the
protocol work in #23. `crc8` is replaced by `crc32`, and `encodedLen(n)` is now
`n + 7`. The 0.2.0 package spoke wire v1 and cannot talk to current firmware.
