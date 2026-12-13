# fiducial:monitoring — Monitoring Skill

This product has the `monitoring` capability, for a product that measures
quantities, switches outputs, runs rules over them and shows them in an app.
It needs the `topology` capability: it refers to its nodes and parameters. A
product that is not like this (a game controller, a flight controller, an
audio device) does not install it; `topology` alone keeps its nodes, buses,
pins and settings consistent.

## The declaration

`monitoring.toml` at the product root:

| Kind | Is | Keys |
|---|---|---|
| `[[point]]` | one measured, switched or computed quantity | `id`, `node`, `kind` (`sensor` · `actuator` · `contact` · `derived`), `quantity`, `unit`, `range`, `tolerance`, a binding (`bus` + `address`, `adc`, `pin` or `net`), `calibration`, `interlock`, `display`, `limits` (parameters drawn as limit lines); a derived point has `from` and `parameters` instead of a binding |
| `[[rule]]` | control logic on one firmware role | `id`, `scope` (a `firmware` value), `reads` (points), `drives` (actuators), `parameters` (topology parameters), `doc`, `reasons` (the codes it can give for a decision) |
| `[[schedule]]` | a weekly timetable edited at runtime | `id`, `scope`, `granularity` (`"5 min"`), `default_when_missing` (`occupied` · `empty`), `timezone` (an IANA zone name) |

## What `fid derive` writes

| Output | From |
|---|---|
| `firmware/<role>/…/points.{rs,h,json}` | the role's points: ids, units, ranges, bindings, interlocks, and each `calibration` key as a column (`Point::Soil1.calibration_dry_mv()`) |
| `firmware/<role>/…/schedules.{rs,h,json}` | the role's schedules |
| `firmware/<role>/…/reasons.{rs,h,json}` | when a rule declares `reasons`: one entry per rule and code, with its catalog key |
| `firmware/<role>/…/timezones.{rs,h,json}` | when a schedule declares a `timezone`: the UTC offset in force from 2024 to 2060, at every change |
| `…/reasons.ts` | the `Reason` union and `reasonKey` for the web |
| `…/points.ts` | points, parameters, nodes and rules for the web |
| `…/cards.ts` | one card per sensor and derived point, with the limit lines it declares |
| `migrations/*.sql` | readings, hourly roll-ups, parameter values, schedule slots (SQLite) |

## Derived points, reasons and time zones

A **derived point** is computed on the node from other points. It declares what
it is and what it depends on; the formula stays in code.

```toml
[[point]]
id = "co2"
node = "room"
kind = "derived"
unit = "ppm"
range = [400, 5000]
from = ["mq135_rs"]
parameters = ["air_r0"]
```

A rule's `reasons = ["air_stale", "air_fresh"]` become the firmware enum
`Reason` and the web union `"<rule>.<code>"`. Every reason needs the text
`reason.<rule>.<code>` in every locale's catalog, or derive names the file and
key. A schedule's `timezone = "Europe/Belgrade"` gives firmware a table of UTC
offsets, so a node computes local time offline and the server never knows about
daylight saving. List `reasons`, `timezones` and `reasons.ts` in the pipeline's
`outputs`; derive names any that are missing.

## What derive refuses

- a sensor without a unit, a range or a binding; a tolerance in another unit;
- two points at one address on one bus (unless two quantities of one device);
- a rule that reads something that is not a point, or drives something that is
  not an actuator, or uses a parameter topology does not declare;
- a reading no rule uses and not `display = true` (an orphan), or one a rule
  uses and also `display = true`;
- a parameter no rule reads; a limit line no rule behind that point uses;
- a derived point with a binding, without `from`, from an actuator or another
  node's point, in a cycle, or reading a parameter of another firmware;
- a reason that is not `snake_case` or is declared twice, and a reason with no
  text in a locale;
- a `timezone` that is not an IANA zone name;
- two nodes sharing firmware with different points.

## What it does not do

It does not run rules, store readings or draw the app; it keeps those
consistent with the declaration.
