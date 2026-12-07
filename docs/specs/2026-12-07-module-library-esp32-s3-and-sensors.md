# Module library: ESP32-S3 and five sensors

**Status:** shipped in 0.51.0. Step 1b item 2.

## Decision

The library gains entries as data, and four optional schema fields so an entry
can state what is true of the part without code naming it.

| Field | On | Meaning |
|---|---|---|
| `price` (optional) | entry | Cost with vendor and the date read. No cited page, no price: BOM shows `unpriced`, the total excludes it, and the part is named below the total. |
| `target`, `connection` | `kind = "mcu"` | MCU part id and how it is flashed. Recorded now; item 1 checks `target` against target rows. |
| `blocked_by` | pin | A radio that disables the pin. The topology decides whether the node uses it (a bus ending at `<node>.<radio>`). |
| `[parameters]`, `repeat` | entry, pin | Per-instance numbers; a pin `X{n}` repeats 1..=N. Out of range is refused. |

Entries: `esp32-s3-devkitc-1`, `mq135-module`, `dht22-module`,
`photoresistor-module`, `soil-probe-resistive`, `level-probe-conductive`.

## What is deliberately not here

- Prices: no vendor page was read, so none are given.
- Output voltage ranges and the divider rule, and the `switched-supply` wire
  use: item 3. The entries already carry the `switched-supply` role on the
  powered pins so item 3 needs no entry edits there; MQ-135 and the soil probe
  gain their output ranges then.
- Target rows and checking `target`: item 1.
