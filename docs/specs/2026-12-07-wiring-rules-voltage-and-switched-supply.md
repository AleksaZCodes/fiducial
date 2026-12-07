# Wiring rules as data: output voltage and switched supply

**Status:** shipped in 0.52.0. Step 1b item 3.

## Decision

| Fact | Where | Rule |
|---|---|---|
| `output_v = { min, max }` | analog output pin | An `analog-in` wire is refused when the highest source on its net, scaled by any divider between, exceeds the board's `adc_max_v`. |
| `adc_max_v`, `gpio_max_ma` | board entry | Item 1 moves these to target rows; the checks read them from the board until then. |
| `kind = "divider"`, `ratio` | library part | `IN`/`OUT` pins with roles `divider-in`/`divider-out`; the source is multiplied by `ratio`. |
| `draw_ma` | module | Summed over the modules on a `use = "switched-supply"` wire and compared to `gpio_max_ma`. |

A check runs only when its facts are declared for an analog input, so a
product's own board or sensor without them behaves as before. A switched
supply is the opposite: powering a module from a pin with no declared limit or
draw is refused, because a wrong guess there burns a pin.

`adc_max_v` is the pin's input limit (the 3.3 V supply), not the ADC's
saturation point, so a 3.3 V sensor needs no divider and a 5 V one does.
