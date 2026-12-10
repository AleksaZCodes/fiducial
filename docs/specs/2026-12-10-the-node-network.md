# The node network: how a node reaches the broker, and the `esp-idf` runtime

**Date:** 2026-12-10
**Status:** accepted; building (part F of `2026-12-07-one-program-many-targets.md`)
**Builds on:** `2026-12-07-one-program-many-targets.md` (runtimes, `Board`),
`2026-12-07-address-space.md` (`reach`, `tunnel`, `[[bus]] discovery`)

---

## Context

A node publishes state and takes commands over MQTT. The platform already derives
the broker (Mosquitto, TLS on 8883, per-device topic ACL), the Cloudflare tunnel
for web hosts, and the server half of discovery (`mdns`, `dns`, `last-known`).
Nothing derives the node half: the `Board` has no network, the `esp-idf` runtime
is a row with no bring-up, and a broker is only reachable from the same LAN.

The deployments to support are four, and one firmware image must work in all of
them, chosen by the declaration, never by a cargo feature:

| # | Shape | What the node has to do |
|---|---|---|
| A | **The Pi is the network.** The Pi runs its own Wi-Fi access point; nodes join it. | Join the declared SSID; the broker is at the access point's fixed address. |
| B | **One LAN.** Pi and nodes share a router. | Join the Wi-Fi; find the broker by mDNS. |
| C | **Several LANs behind routers.** Different subnets, so no multicast between them. | Join the Wi-Fi; find the broker by a DNS name or a declared address. |
| D | **The internet.** The broker is reached through a Cloudflare tunnel. | Join any Wi-Fi with a route out; connect to `wss://<public host>/mqtt` on 443. |

## Decisions

1. **The ways are a list; the list is the topology.** `[[bus]] discovery` gains
   two ways beside `mdns`, `dns` and `last-known`: `address` (a declared
   `host:port`, for A and for a routed LAN with no DNS) and `public` (the `wss`
   URL of a public host, for D). A node resolves them in order and takes the
   first endpoint that answers *and* proves itself. Shape A is `["address",
   "mdns"]`, B is `["mdns", "last-known"]`, C is `["dns", "address"]`, D is
   `["public"]`, and a product that must work in two of them lists both, with the
   local ways first so the internet is the fallback and never the default.
2. **Identity decides, names only find.** Unchanged from 0.59.0: an endpoint is
   accepted only if its product and deployment match and it authenticates. On the
   direct ways the certificate must chain to the CA provisioned into the node; on
   `public` the certificate is Cloudflare's, so the node validates it against the
   ESP-IDF certificate bundle and the host name, and what proves *which broker*
   is the per-device credential the broker accepts.
3. **Every device has its own credential and its own ACL.** The device id is the
   MQTT user; its password is written by `fid provision` and never committed. The
   ACL the platform already derives is the only thing that decides what a device
   may publish or read, on every way. No way is anonymous.
4. **The tunnel carries MQTT as WebSocket.** A Cloudflare tunnel proxies HTTP, so
   `public` is MQTT over WebSocket: Mosquitto gets a loopback-only `websockets`
   listener, Caddy proxies `/mqtt` on the public host to it, and the raw 8883
   port stays unpublished on a host with `reach = "public"` and no direct way.
5. **The Pi as access point is derived, not documented.** `[deploy]
   access_point = "<ssid>"` derives a NetworkManager hotspot profile (and the
   script that installs it) at a fixed address; the passphrase is a secret named
   in `fid doctor`, never a value in the file.
6. **A node may know several Wi-Fi networks.** `fid provision` writes a list
   (field network, then the Pi's own), tried in order. A node with no route to a
   broker still runs its local rules: the pump logic never depends on the link.
7. **One network trait, two runtimes.** `fiducial-board` gets a `Network` part of
   the `Board`: join, resolve the way list into an endpoint, and an MQTT session
   (publish, subscribe, last will, next event). Programs see only that. The
   resolver, the way order and the accept rules are plain code in
   `fiducial-board`, host-tested once, and each runtime supplies only the
   transport: `esp-idf-svc` (std) first, then `embassy-net` with `esp-radio`,
   `rust-mqtt` and `embedded-tls`.
8. **`esp-idf` is a real runtime, not a placeholder.** The runner it derives is a
   std crate: the target triple per chip (`riscv32imac-esp-espidf` for the C6,
   `xtensa-esp32s3-espidf` for the S3), `build-std`, `ldproxy`, an `sdkconfig`
   derived from the unit, and the ESP-IDF location from the environment.

## What was checked, and where

A probe in this container built an ESP32-C6 binary for `riscv32imac-esp-espidf`
with `esp-idf-svc` 0.54 and an `EspMqttClient` opened on a `wss://` URL
(ESP-IDF v5.4.1, `esp-idf-sys` 0.39), so the std runtime can be built and linked
here for the RISC-V chips. Two facts about reaching the toolchain through this
container's proxy: `github.com` clones are refused, so ESP-IDF is used from the
release archive on Espressif's mirror (`dl.espressif.com/github_assets/...`), and
the Rust fork for Xtensa is installed from GitHub, which is also refused. So the
ESP32-S3 `esp-idf` build runs only in CI, as the S3 `embassy` build already does.
Nothing was run on a board.

## Build plan

| Part | Contents | Verified here |
|---|---|---|
| F1 ✓ 0.67.0 | `fiducial-board::net`: the `Network` part of `Board`, the way list, the resolver and the accept rules; `address` and `public` ways in the bus declaration, `fid provision` writes the Wi-Fi list | host tests |
| F2 ✓ 0.68.0 | The `esp-idf` bring-up for the ESP32 family: GPIO, ADC, storage, identity, reset reason; the derived std runner; C6 linked, S3 in CI | C6 links |
| F3 ✓ 0.69.0 | The node's network on `esp-idf-svc`: Wi-Fi with several networks, the resolver, MQTT over TLS and over WebSocket, SNTP | C6 links |
| F4 ✓ 0.70.0 | The server's half: the WebSocket listener and `/mqtt` route, the access point, the unpublished 8883 | derived text; Caddy, Mosquitto and NetworkManager not run |
| F5 ✓ 0.71.0 | The same `Network` on `embassy`: `esp-radio`, `embassy-net`, `rust-mqtt`, `embedded-tls` | links |
| F6 ✓ 0.72.0 | The derived CI workflow from `fid build --matrix` | `fid derive --check` |
| F7 ✓ 0.73.0 | A bus declaration for serial and I²C | host tests |

## Not built

A node-to-node path (nodes talk through the broker), a second broker, OTA over
the public way (`fiducial-ota` covers the signing; the transport is its own
decision), and any change to the pump rules: they stay local and never wait for
the link.

## Shipped in part F2

The `esp-idf` runtime builds for the ESP32 family: `[hal.esp-idf]` in a target row
carries its own toolchain (`triple`, `channel`, `build_std`), a `linker`, `env`
for the compile and `build_deps` (`embuild`), and a unit's group, link flags and
output path follow the runtime's triple, not the target's. `fid build` of an
ESP32-C6 `esp-idf` unit links a `std` binary in this container (about two minutes
once ESP-IDF is downloaded and built), through `esp-idf-sys` 0.39 and
`esp-idf-svc` 0.54 on ESP-IDF v5.4.1.

- **The toolchain is pinned to a release, `1.100.1`, with `RUSTC_BOOTSTRAP=1`
  for `-Zbuild-std`,** not a nightly: the first build, on `nightly-2026-12-01`,
  failed compiling `std` for this triple (`libc::stat` has no `st_atime`), and
  the release that the earlier probe used builds. The row's comment says why.
- **A rustup channel can now be a release or a dated nightly:** the installed
  check matched only the first word of a `rustup toolchain list` line, so
  `nightly-2026-12-01` and `1.100.1` read as missing; and a `std` triple is no
  longer asked of `rustup target add`, which cannot install it.
- **Storage is NVS, not raw flash.** The `esp-idf` board keeps a program's values
  in the chip's NVS partition under a 56-bit hash of the key (NVS keys are at most
  15 bytes); the target's `[storage]` sectors are not used by this runtime. The
  identity is read from the config region by `esp_flash_read`, written by the same
  `fid provision` command as on the other runtimes.
- **The delay is the ESP-IDF task timer** (`EspAsyncTimer`), so concurrent futures
  keep running while one waits, on `esp_idf_svc::hal::task::block_on`.
- **Verified here:** the C6 unit derives and links, with an analog net, an output
  and the NVS storage compiled in. **Not verified:** anything running; the
  ESP32-S3 `esp-idf` build (Xtensa, `espup`); the build from a clean machine,
  which a non-gating CI job (`firmware (ESP32-C6, esp-idf)`) now tries.

## Shipped in part F3

An `esp-idf` node now has a `Network`: `runtimes/esp-idf/esp32/network.rs`,
over `esp-idf-svc`'s async Wi-Fi, SNTP and MQTT client, behind the same
`fiducial_board::net` traits the program never sees.

- **Wi-Fi:** up to four networks from the config region (`wifi.ssid` and
  `wifi.<n>.ssid`, with `.password`), tried in order, then SNTP, since TLS needs
  a clock.
- **Endpoints** come from `Provisioned::candidates` in the bus's order. Direct
  ways use `mqtts://` pinned to the provisioned CA; `public` uses `wss://` with
  the public root bundle; the last good one is stored in NVS (`fid_net`). The
  port is provisioned (`mqtt.<bus>.port`), default 8883.
- **mDNS** is a managed IDF component (`espressif/mdns`), fetched from Espressif's
  registry, so it is added to the build only for a unit whose buses list the
  `mdns` way (`[hal.esp-idf] components`, `when_way`). The code is behind a cfg
  and was **not compiled here**: the registry host is not reachable from this
  container.
- **Size:** with Wi-Fi, TLS and MQTT the image was 1.19 MiB against the default
  partition's 1 MiB. The derived `esp-idf` workspace builds `opt-level = "s"`
  with LTO, and ESP-IDF's C side for size; it links under the limit.
- **Verified here:** the C6 unit derives and links with the network compiled in.
  **Not verified:** a connection to any broker; the mDNS build; S3.
- **Known limit:** the node checks only the A record of an mDNS answer, not the
  TXT `product`/`deployment` of `accepts`.

## Shipped in part F4

The server's half, derived by `fid derive` for `deploy = "compose"`:

- **The `public` way's server side.** When a bus lists `public`, Mosquitto gets a
  `protocol websockets` listener on 9001 and Caddy answers `/mqtt` on the public
  host with `reverse_proxy mosquitto:9001`. The listener is plain text and is not
  published on the host: only Caddy, on the Compose network, reaches it, so
  loopback-only (decision 4) became network-internal, which is what lets a
  second container reach it. TLS ends at the tunnel's edge, as for every public
  site. Per-device credentials and the ACL apply on this listener as on 8883.
- **The unpublished 8883.** A bus whose ways are only `public` and `last-known`
  has no direct way, so the broker publishes no port.
- **The access point.** `[deploy] access_point` (and `access_point_address`,
  `access_point_interface`) derives `deploy/access-point/install.sh`, a
  NetworkManager `shared`-mode hotspot; the passphrase is read from
  `ACCESS_POINT_PASSPHRASE`, never written. Changed from the spec: it is not
  named in `fid doctor`, because the compose secrets (`TUNNEL_TOKEN`, the DNS
  token) are not either; the script's header and the capability name it.
- **Several Wi-Fi networks.** `fid provision` accepts `wifi.<n>.ssid` and
  `.password` for n 2 to 4, as pairs, for a node that has Wi-Fi.
- **Verified here:** the derived text (tests), the generated script passes
  `sh -n`. **Not verified:** Caddy, Mosquitto, Cloudflare's tunnel and
  NetworkManager were not run, and neither was a node connecting to either.

## Shipped in part F5

The same `Network` on the `embassy` runtime, for the ESP32 family: `esp-radio`
(Wi-Fi), `embassy-net` (DHCP, TCP, DNS, mDNS), `embedded-tls` (TLS 1.3, the chain
checked to the provisioned CA) and an MQTT 3.1.1 client that lives in
`fiducial-board` (`mqtt`, `pem`) and is host-tested once. A unit gets all of it
only when its buses declare `discovery`: `[hal.embassy] net_deps` in the target
row is added to such a unit alone, and a unit with no link carries no radio.

- **The embassy ESP stack moved up one generation** (`esp-hal` 1.3, `esp-rtos`
  0.5, `esp-bootloader-esp-idf` 0.7, `esp-backtrace` 0.21, `esp-println` 0.19,
  `esp-storage` 0.11), because `esp-radio` needs `esp-hal` 1.3 (its 0.17 and 0.18
  releases resolve against older `esp-sync` and `esp-hal` than the stack had and
  fail to build). The only changes the move needed: `esp_rtos::start` takes the
  timer alone, and the ADC calls return a `Result`. `esp-radio` is a release
  candidate (`1.0.0-rc.0`); that is the version that pairs with the stack.
- **MQTT is ours, not a crate's.** `rust-mqtt` 0.6 is MQTT 5 with a large
  generic surface; the node needs CONNECT with a will and a password, QoS 0
  publish and subscribe, and what the broker sends back, which is a few hundred
  lines with host tests (`fiducial_board::mqtt`). It has no timer: the session
  connects with a keep-alive of 0 and the socket's own TCP keep-alive notices a
  dead link, because a read is not cancel-safe and a ping timer would need one.
- **The names.** `embedded-tls` checks the certificate's name; the node
  connects to the name the way gave (mDNS name, DNS name, or the host of
  `address`) and the certificate must carry it. A broker whose certificate has no
  matching name needs it added; the CA is what proves it is the broker.
- **TLS 1.3 only.** `embedded-tls` speaks nothing older, and the derived
  Mosquitto had `tls_version tlsv1.2`; that line is gone, so Mosquitto offers 1.2
  and 1.3. The broker certificate must be ECDSA P-256 (the verifier built in).
  `rustls-webpki` was not an option: it needs `ring`, which has no bare-metal
  build.
- **What this runtime does not do:** the `public` way (WebSocket, public roots;
  a node that must be reached from the internet runs on `esp-idf`);
  `last-known` is remembered until the next reset, not across one; the clock is
  not set, so the certificate's dates are not checked; an mDNS answer's TXT
  record (product, deployment) is not read. S3 is built by CI only.
- **Verified here:** the C6 unit with a bus derives and links with the radio,
  the IP stack, TLS and MQTT; the MQTT client and the PEM decoder pass host tests
  (a scripted broker, a QoS 1 message, an oversized one, a refused credential).
  **Not verified:** a connection to anything. The TLS verifier and the Wi-Fi
  task have only been compiled.

## Shipped in part F6

A product that builds firmware gets `.github/workflows/firmware.yml` from
`fid derive`, so the machine that builds in CI is described by the same groups
`fid build` runs. The `topology` capability's `firmware-ci` pipeline (executor
`fid-firmware-ci`) writes one job per toolchain group. A job installs `fid` at the
product's pinned version (the release binary, checksum-verified, as the product's
own CI does), the host tools the group's runtimes need, and then builds each unit
by the node that runs it with `fid build --setup <node>`, which installs the Rust
toolchain and targets. The host tools:

- `libudev-dev` always (the flashing crates link it);
- `cmake`, `ninja-build`, `python3-venv`, `libusb-1.0-0` and `ldproxy` (pinned) for
  a group with an `esp-idf` unit;
- `espup` (pinned) and the Xtensa toolchain for a group `fid` installs with `espup`.

The inputs are `topology.toml`, the product's target rows and module library, so a
node that changes target moves a unit between groups and `fid derive --check`
fails until the workflow is re-derived. A product with no node running firmware
on a board derives nothing (a workflow with no jobs is not accepted by GitHub).

- **Verified here:** derived text; a product with an Xtensa and a stable group gets
  both jobs, a node moved between them makes `--check` fail.
- **Not verified:** the workflow has not run on GitHub; the `espup install` and
  `ldproxy` steps are the ones the platform's own CI uses.


## Shipped in part F7

No new declaration was needed: the topology already declares `i2c`, `rs485`,
`rs232` and `uart` buses and the hardware file already wires a module that speaks
one. What was missing was the step between them, so a program had a bus name and
the board no pins. Now a unit carries `buses`: for each such bus its nodes join,
the controller pin on the wire to the module that speaks the bus's protocol, per
signal (`i2c-sda`, `i2c-scl`, `uart-tx`, `uart-rx`, named by the module's own pin
role, so a serial line is crossed between the module and the controller), and the
baud rate the topology gives. The program asks for it by the bus's id, which is
what the host sim already served (`board.i2c("light")`).

- Nodes that share a unit must reach the same buses, as they must wire the same
  nets.
- A bus whose wires are not all drawn is left out; `fid validate` already reports a
  bus no module is wired to.
- **Not built:** a driver on any chip runtime. A program that asks for a serial
  line or an I²C bus gets `NotDeclared` on a chip, and `fid build` prints a note for
  a unit that declares one. The pieces left are the bring-up's `serial` and `i2c`
  for each runtime (`esp-idf`'s `UartDriver` and `I2cDriver` behind
  `embedded-io-async` and `embedded-hal-async`; the HAL peripherals on `embassy`)
  and a pin check of the controller's own bus roles.
- **Verified here:** host tests (the pin resolution for an I²C and a serial bus,
  a bus with no module on it, the unit and the matrix JSON). Nothing on a chip.
