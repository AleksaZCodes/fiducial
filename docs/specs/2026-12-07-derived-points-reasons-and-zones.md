# Monitoring declares derived points, rule reasons and schedule time zones

**Date:** 2026-12-07
**Status:** accepted; built (0.49.0)
**Supersedes:** nothing

---

## Context

`monitoring.toml` knew three kinds of point (sensor, actuator, contact), rules
that read and drive them, and schedules. Three facts a controller needs had no
home, so each lived twice or in code:

- **A value computed on the node.** A gas sensor's resistance becomes an
  estimate through a formula and a calibration parameter; an average over a
  window is another. The estimate is shown, stored and read by rules like a
  measurement, but nothing declared that it exists, what it is computed from or
  which parameter it needs, so a parameter used only by that formula failed
  derive as "read by no rule".
- **Why a rule decided.** "Blind lowered" without "because the sun is high" is
  an actuator with no explanation. The reason codes lived as strings in firmware
  and again in the app's texts, and nothing checked that every code had a text
  in every locale.
- **Local time.** A weekly timetable is read in local time. A node with no
  network cannot ask a server what the offset is, and a server that publishes a
  schedule should not have to know daylight saving.

## Decision

1. **`kind = "derived"`** is a fourth kind of point. It declares `unit`, `range`,
   `from` (points on the same node: sensors, contacts or other derived points)
   and `parameters`. The formula stays in code. Derive refuses a derived point
   with a binding (`bus`, `address`, `adc`, `pin`, `net`, `interlock`,
   `calibration`), without `from`, from an actuator, from a point that is not on
   its node, in a cycle, or reading a parameter of another firmware. A parameter
   a derived point reads counts as read; a sensor a derived point is `from`
   counts as read. A derived point shows in tables, cards, the web types and
   `rules.md` like a measured one; its `from` appears in `points.ts`.
2. **`[[rule]] reasons = ["…"]`** lists the reason codes a rule can give, in
   `snake_case`, unique per rule. Derive writes `reasons.{rs,h,json}` per
   firmware (an enum `Reason` with the rule, code and catalog key of each) and
   `reasons.ts` (`REASONS`, the `Reason` union `"<rule>.<code>"` and
   `reasonKey`). Derive reads the product's message catalogs and fails, naming
   file and key, when a locale lacks `reason.<rule>.<code>`.
3. **`[[schedule]] timezone = "<IANA zone>"`** is checked against the IANA
   database embedded in the platform. Derive writes `timezones.{rs,h,json}`: for
   every such schedule the UTC offset in force at 2024-01-01 and at every change
   until 2060-01-01, found to the second. A node finds local time as the last
   entry whose `from_utc` is not after now.

## Why not the alternatives

- **A formula language for derived points.** It would put arithmetic in a
  declaration, to be interpreted on every node. The declaration states what the
  value is and what it depends on; the code states how.
- **Free-text reasons.** The explanation would be written twice and checked by
  nobody. A code with a required text per locale cannot reach a screen untranslated.
- **A POSIX TZ string such as `CET-1CEST,M3.5.0,M10.5.0/3`.** It cannot express
  a zone whose rule changed during the product's life. A table of instants can,
  and a node needs no rule parser.
- **The server publishes the offset.** A node offline across a daylight-saving
  change would run an hour wrong, and the server would hold a fact the
  declaration already holds.

## Consequences

The table is as large as the zone's changes over 36 years (about 73 entries for
a zone with daylight saving). After 2060 a node holds the last offset; the
window is a constant of the platform, moved by a release.

## What this deliberately does not do

No expression language, no per-locale reason parameters, no zone rules past the
window, and no derived point that is also an output.
