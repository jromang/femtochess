# Drivers: Ethernet, Wi-Fi and Bluetooth

## Ethernet (#223)

After step 18 a separate task starts the P4 EMAC in RMII mode and the IP101GRI
(address 1, Espressif's `ip101` 1.1.0). The boot never waits for a cable or DHCP.
The task also runs if the C6 fails. Bluetooth and Wi-Fi setup stay on the C6.

The Ethernet DHCP client uses `ETH_DEF` with route priority 150, above the station's
100. ESP-IDF switches the default route and DNS together. The station stays joined
for fallback. Established streams reconnect through their usual retry paths.
Settings → Wi-Fi shows the wired address separately from the remembered SSID.
The phone's setup network retains its own address. mDNS announces `femtochess.local`
and browses all three interfaces. With the `emu` feature, the P4 announces
`femtochess-emu.local` instead. The virtual network can forward multicast
to the host LAN, where a physical board may already use the normal name.
The emulator's private addresses need not be reachable from the LAN.

From the repository root with `ESP_EMU` set (see [In Espressif's emulator](emulator.md)):

```sh
python3 tools/esp-emu/run.py --scenario ethernet --no-radio
python3 tools/esp-emu/run.py --scenario ethernet
```

These scenarios need no SD card, e-board, BLE client or screen capture. Both check
the first frame, DHCP (10.0.3.2), HTTPS 200, SNTP and an mDNS query. The second
also joins the virtual C6 station (10.0.2.2). Its `emu-ethernet` build alone stops
and restarts the EMAC, checking the default interface address used for sign-in at each transition.

On Ethernet and again during Wi-Fi fallback, the board connects to its own DHCP
address. The check opens FemtoChess Web, the Wi-Fi setup page and the Lichess
sign-in page together. It verifies pairing, refusal of a reused code and denial
of an old key by a fresh Web service. It checks the destination of the Lichess
redirect without following it. This exercises the HTTP listeners and the
`femtochess.local` Host header. Use a second device on the LAN to check name
resolution and traffic over a physical link.

The dual run also reads back the C6 station's WPA-PSK minimum and security ordering.
Use `--wifi-auth wpa2-psk` or `--wifi-auth wpa3-sae` to test each mode separately.
Esp-emu 1.6.0 has no WPA1 access point, so this cannot test a WPA1 handshake.
Do not reuse a plain `emu` build for that run.

The `emu-ethernet` application measured 10,835,184 bytes (65.09% of its partition). ESP-IDF allocates 20 RX and
10 TX buffers of 512 bytes each in internal DMA RAM (15,360 bytes, excluding
descriptors and alignment). In esp-emu 1.6.0 the free internal DMA heap went from
219,623 to 197,531 bytes with both chips running, and from 232,867 to 185,511
bytes with the P4 alone. These differences include concurrent startup allocations.
The dual run selected 10.0.3.2 → 10.0.2.2 → 10.0.3.2. ESP-IDF logged multicast
filter removal errors during the simulated stop. The mDNS query found no bridge,
so discovery after restart remains unverified. The physical RJ45 link, 10 Mbit/s negotiation and
a long-running DHCP renewal remain unverified.

## The C6 module and the network

`src/hosted.rs`, `src/net.rs`, `src/wifi.rs`, `src/https.rs`, `src/localnet.rs`, `src/improv.rs`
and `components/femtochess_net/shim.c`.

- **The link** (ESP-Hosted over SDIO slot 1, 4 bits, 40 MHz; CLK 43, CMD 44, D0–D3 45–48, the
  module's reset on 42; the factory firmware's queues of 8): ESP-Hosted's constructor sets up its
  side before `main` (the SDMMC host and its tasks). At step 3, `net::start` creates the shared event loop and
  initialises the network stack. The `radio` thread resets
  the module as the factory firmware does (`esp_hosted_manual_reset()`: GPIO 42 low 100 ms, high,
  1.2 s to start) and asks ESP-Hosted for the link
  (`esp_hosted_connect_to_slave()`: the module's SDIO card initialised, reset once more if it does
  not answer, `CONFIG_ESP_HOSTED_SLAVE_RESET_ONLY_IF_NECESSARY`, then its first event awaited, 20 s
  at most); the link is up when the module answers the request for its version. ESP-Hosted's
  options to restart the board when the module does not answer or the link fails are off (its
  defaults have them on; the factory firmware turns them off too): the board goes on without
  Wi-Fi. After step 17 the boot waits for the outcome until 12 s after the radio's start
  (`net::LINK_WAIT`: the reset, ESP-Hosted's own wait of some 6 s for a module that does not
  answer, Wi-Fi's start); a module that answers later is left unused until the next
  start.
- **The versions**: ESP-Hosted's here (2.13.1, built in) and the module's firmware's, which
  ESP-Hosted compares itself when the module first speaks: the same major and minor versions are
  compatible; otherwise it warns (`Version mismatch: Host [..] > Co-proc [..] ==> Upgrade
  co-proc to avoid RPC timeouts`, or the other way), and step 18 says so. The module also tells
  its chip and its firmware's project, version, ESP-IDF and build date, when its firmware knows
  the requests. Read the actual versions from step 18 before diagnosing a timeout.
  The factory project's dependency lock describes its host build. An installed module
  can run a different network adapter. See [the compatibility checks](#changing-esp-hosted).
- **Wi-Fi** (`platform::Wifi`, `src/wifi.rs`): ESP-IDF's `esp_wifi` API, forwarded to the
  module by `esp_wifi_remote`, through `esp-idf-svc`'s driver and network interfaces. The
  module's driver runs without its NVS: it keeps no network and never joins one by itself (the
  networks are the application's, `femtochess_wifi::known`, in our secrets); a network the
  module's firmware joined by itself at its start (some ESP-Hosted builds keep one) is left as the
  station starts. The station joins
  what the application's Wi-Fi service asks (the remembered networks at the boot, again when one
  drops, the one a phone chose). The station scans every channel. With a password it accepts
  WPA-Personal (WPA-PSK), WPA2 and WPA3 (SAE with both PWE methods). It prefers stronger
  security over signal strength for the same SSID. This also applies to saved networks.
  Prefer WPA2-AES or WPA3 where available. Legacy WPA/TKIP is deprecated. Without a password,
  the station still sorts by signal strength. It uses protected management frames when offered
  and gives DHCP the hostname `femtochess`. Joining waits up to
  25 s for an address; the module's reason for giving up is told as the application's failures
  (201 and 212: not found; 14, 15, 202, 204: wrong password; 210 and 211: incompatible
  Wi-Fi security; others by number). The access point for the set-up (`FemtoChess-XXXX`, WPA2-AES,
  its 8-digit password on the screen, 4 phones at most) is 192.168.4.1/24, its DHCP server giving
  the board itself as the phones' DNS (the captive page answers every name); it runs alongside
  the station (APSTA), on the station's channel while it is joined (the radio has one channel:
  the station joining a network on another channel moves the access point, and the phone on it
  reconnects), else on channel 1. Before anything starts, the access point is given a hidden name
  and a random password: the module would otherwise open it, for a moment, under its default name
  without a password. ESP-IDF's default country (`01`, policy auto) scans channels 1 to 11
  actively and 12 to 14 passively: a network on 12 or 13 is found more slowly; once joined, the
  station takes the access point's country. Power saving stays ESP-IDF's default (the modem
  sleeps between beacons), which Bluetooth LE on the same module (#51) needs.
- **HTTPS** (`platform::Http`, `src/https.rs`): ESP-IDF's HTTP client through `esp-idf-svc`, TLS
  by mbedTLS with ESP-IDF's full certificate bundle, one connection a request (closed when its body
  is dropped). Timeouts: 10 s to connect, as the PC's, and for the response's headers and each
  write; a body may be silent 90 s (Lichess's streams send something every few seconds, and the
  application's own limits are 20 s and 60 s) before its read fails, so that a connection the
  network lost frees its thread; TCP keep-alives (after 20 s, every 5 s, 3 tries) notice a dead
  connection sooner. A read takes what has come as it comes: `esp_http_client_read` fills the
  whole buffer it is given, waiting up to its timeout for the rest, so a read waits for one byte,
  then takes what is already there with the client's timeout at 0. A POST always carries its
  length (without it the client sends the body chunked). Only GET follows redirects, as ureq on
  the PC; the user agent is `FemtoChess`. Headers are never logged (the Lichess token). mbedTLS's
  memory is in PSRAM (`CONFIG_MBEDTLS_EXTERNAL_MEM_ALLOC`: its 16 KB in and 4 KB out buffers, its
  contexts and the certificates parsed, some 40 to 50 KB a session); the first request logs its
  time and the memory taken while its connection is open.
- **The local network** (`platform::LocalNetwork`, `src/localnet.rs`): TCP connections with
  std's `TcpStream` over lwIP, as on the PC; the computers' services found with Espressif's mDNS
  (a PTR query of `_femtochess-uci._tcp`, its answers' instance names, addresses, ports and TXT
  records; the address asked for when an answer did not carry it). The board announces its hostname
  `femtochess.local`. The computers advertise the UCI service. The listening sockets (the set-up page on port
  80 and the captive DNS on 53, `femtochess_wifi`; the Lichess sign-in's return page on 8645) are
  std's, opened by the application: lwIP has 16 sockets (`CONFIG_LWIP_MAX_SOCKETS`, 10 by
  default).
- **The network's time**: lwIP's SNTP (`0.pool.ntp.org`, through `esp-idf-svc`), started at step
  18, asked again when either interface gets an address; each synchronisation (then every hour)
  sets the system's time, and the application's loop sets the clock chip from it
  (`clock::BoardClock::set_from_network`, which also clears its lost-time flag): `clock: set from
  the network's time, …`. The games are dated from then on, and after a power cut by the clock chip.
- **Improv Serial on the USB console** (`src/improv.rs`, `femtochess_wifi::improv`): right after
  flashing, the installer's page offers to set Wi-Fi up over the same cable. ESP-IDF's
  USB-Serial-JTAG driver is installed at the start for the console's input, and the console's
  output goes through it too (a log line still never blocks without a computer reading: the
  driver drops what it cannot send after 50 ms). The `improv` thread reads the console and
  answers the board's state and its firmware at once (`FemtoChess`, its version, `ESP32-P4`),
  from the boot on; the application's loop hands it the installer's requests (join a network,
  scan) for the Wi-Fi service, and the service's news back (joined, failed, the networks).
  Packets are written whole, each after a newline, without the console's `\n` to `\r\n`
  translation. Without Wi-Fi, a request to join fails at once ("unable to connect"). It takes
  3 KB of IRAM (the ring buffer's interrupt-safe functions, which the driver needs) and its
  thread's 8 KB of stack.
- **Bluetooth LE** goes over the same link (below, "Bluetooth LE"); Wi-Fi's power saving is kept
  for the coexistence.
- **The module's firmware from the card** (`firmware/c6-hosted.bin`): not done. It would be
  ESP-Hosted's OTA over the same link, after step 18: the image's header and version read and
  compared with the module's, then `esp_hosted_slave_ota_begin()`, `esp_hosted_slave_ota_write()`
  in parts read from the card (1 to 4 KB), `esp_hosted_slave_ota_end()`,
  `esp_hosted_slave_ota_activate()`, the module reset, and the link brought up again (ESP-Hosted's
  `host_performs_slave_ota` example does this from a partition or over HTTP). An image ESP-Hosted
  does not accept leaves the module's running firmware as it was.
- **Memory**: static, 5.6 KB more of internal RAM (lwIP's DNS table 1.2 KB, its sockets and ARP
  table, mDNS's packet buffer 1.5 KB, the Wi-Fi's OS functions 0.5 KB). At run time (estimates,
  to be read on the board): the tasks' stacks in internal RAM, lwIP's 3 KB, the event loop's
  6 KB, mDNS's 4 KB, `radio`'s 12 KB until it ends; the
  services' 16 KB each, three always there (Wi-Fi, Lichess, the computers), four more during an
  online game (the events' and the game's streams and their readers), the set-up page's clients
  for a moment; ESP-Hosted's tasks were there before (its constructor). Some 60 KB of internal
  RAM without a game online, 125 KB with one. In PSRAM: mbedTLS (40 to 50 KB a session, two or
  three at once in an online game), lwIP's buffers (`CONFIG_SPIRAM_TRY_ALLOCATE_WIFI_LWIP`),
  ESP-Hosted's (`CONFIG_ESP_HOSTED_MEMPOOL_PREFER_SPIRAM`), the HTTP client's (4 and 2 KB).
  To estimate the network's memory use, enable `stack-report` and compare the `network:`
  and `bring-up` reports. Other tasks run during step 18, so the difference is approximate.
  Check the first HTTPS request's log entry and each service's stack high-water mark before
  reducing the 16 KB default (`CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT`).

## Changing ESP-Hosted

Keep the 2.x host while the card updater and recovery images target that generation.
The [upstream migration guide](https://github.com/espressif/esp-hosted-mcu/blob/main/docs/migration.md)
lists a 3.x host with a streaming 2.x module as backwards compatible. The converse
is unsupported. In particular, a P4 rollback to 2.x must remain possible while
trialling a new host with the installed C6.

1. Establish a baseline with both ends on the locked version in esp-emu. On the
   hardware record the versions, link time, DHCP, HTTPS, BLE board dump and free
   memory with Wi-Fi and BLE in use together.
2. Port the host in isolation. ESP-Hosted 3 rejects the two legacy Hosted NimBLE
   settings in `sdkconfig.defaults`. Use `CONFIG_ESP_HOSTED_HOST_FEAT_BT` with
   IDF's NimBLE stack. Bind HCI with `esp_hosted_bt_host_stack_setup` after the
   SDIO link comes up and before `nimble_port_init`. Check the SDIO pins and
   reset timing against the generated configuration.
3. Test the new P4 with the existing module first. Reset each side separately
   during traffic. Repeat the checks above after reconnecting. If the P4 fails,
   restore its known working application over USB with the C6 unchanged.
4. Before updating a C6, verify an independent recovery route for that module
   and a compatible P4 recovery image. Test the matched 3.x pair and interrupted
   updates on spare hardware. Once the C6 runs 3.x, recover the P4 with a 3.x
   host. A 2.x P4 image alone cannot recover that pair.

## Bluetooth LE

`src/ble.rs` and `components/femtochess_ble/shim.c`.

- **The link**: Bluetooth LE goes over the C6 module's link (step 18). The host stack runs on the
  P4: ESP-IDF's NimBLE, without a controller (the P4 has none: `CONFIG_BT_CONTROLLER_DISABLED`,
  NimBLE's UART transport off); the controller is the module's. ESP-Hosted carries the HCI packets
  between them over the same SDIO bus as Wi-Fi, each with its header (its "Hosted HCI", VHCI:
  `CONFIG_ESP_HOSTED_ENABLE_BT_NIMBLE`, ESP-Hosted's `vhci_drv.c` being NimBLE's transport). Once
  the link is up and Wi-Fi started, the `radio` thread asks the module to initialise and to enable
  its controller (`esp_hosted_bt_controller_init()`, `esp_hosted_bt_controller_enable()`: since
  ESP-Hosted 2.5.2 the module starts with it off), starts NimBLE's port, registers the Pegasus's
  service, starts NimBLE's host task, and waits up to 5 s for NimBLE's sync with the controller (a
  dozen HCI commands: its reset, its features, its buffers); then reads our address and the
  controller's version (HCI's Read Local Version Information) for the log. The order is that of
  ESP-Hosted's own example for a P4 with a C6, `host_nimble_bleprph_host_only_vhci`. Wi-Fi and
  Bluetooth LE share the module's one radio: the module's firmware arbitrates (its coexistence); the
  host keeps Wi-Fi's modem sleep (ESP-IDF's default), which the coexistence needs.
- **The module's firmware**: whether M5Stack's has Bluetooth is not known. ESP-Hosted logs what
  the module's firmware offers when it starts (`transport: Features supported are: * WLAN, - HCI
  over SDIO, - BLE only` when it has Bluetooth over SDIO). Without Bluetooth, the request to
  initialise the controller fails, step 19 says so and the boot goes on without it; the fix is the
  module's firmware, ESP-Hosted's slave built for the C6 with its defaults (Bluetooth on, its HCI
  over the transport, `CONFIG_BT_LE_HCI_INTERFACE_USE_RAM`), flashed as "The module's firmware
  from the card" above would.
- **esp-idf-sys's bindings**: they include the controller's header, `esp_bt.h`, whenever
  `CONFIG_BT_ENABLED` is set, and ESP-IDF (v6.1, v6.1.1) has none for the ESP32-P4.
  `components/femtochess_ble/bindgen/esp_bt.h` is an empty one in its stead, seen by the bindings'
  compilation only; ESP-IDF's own sources include `esp_bt.h` only with a controller.
- **Why not `esp32-nimble`** (crates.io, 0.14): its `BLEDevice::init()` calls the controller's own
  functions (`esp_bt_controller_mem_release()`; `esp_ble_tx_power_set()` for its power levels),
  declared in that `esp_bt.h`; it never starts the module's controller (ESP-Hosted's requests); it
  waits for NimBLE's sync for ever, which would hang the boot with a module without Bluetooth; and
  it initialises the NVS itself, erasing it on some errors, where the game in progress and the
  secrets are. `esp-idf-svc`'s own NimBLE wrapper is left out of its builds for the ESP32-P4 (it
  needs the chip's modem). The shim calls NimBLE's C API directly, its GATT table a C structure.
- **The Pegasus emulation** (`Uart`, the platform's `BleUart`): the Nordic UART service
  (`6e400001-…`, `femtochess_eboard_proto::pegasus`), a characteristic the phone writes (`…0002`,
  with or without a response) and one we notify (`…0003`), advertised as `PCS-REVII-081500` (the
  name DGTCentaurMods' emulator uses, with which DGT's app connected to the simulator on iOS),
  connectable, every 100 to 150 ms: the flags and the service's UUID in the advertisement, the name
  in the scan response (both do not fit in its 31 bytes; phones scan actively and see both); the
  GAP device name is the same. A phone is connected, for the application, once it subscribed to the
  notifications (as with the simulator's BlueZ peripheral); what it writes comes to `poll()`, and
  `notify()` sends a message in notifications of the connection's MTU less 3 bytes (20 until the
  phone exchanges a larger MTU; NimBLE offers 256), waiting up to half a second for a buffer when
  NimBLE has none. The advertising stops while a phone is connected (one at a time) and starts
  again at its disconnection, and after NimBLE resynchronises with the controller. No pairing is
  needed: the characteristics ask for no encryption; a phone that asks to pair gets "Just Works"
  without bonding (nothing kept).
- **The e-boards over Bluetooth LE** (`Boards`, `BleLink`; #138): while no board is on the USB-A
  port, the e-board's reader looks for one over Bluetooth, once Bluetooth LE is up: an active scan
  of 3 s every 10 s (50 ms every 100 ms, the radio shared with Wi-Fi and the advertising), for an
  advertised name holding `Chessnut` (PicoChess's rule; Chessnut's boards advertise "Chessnut Air"
  and the like). The first found is connected (NimBLE gives up after 8 s), the MTU exchanged
  (Chessnut asks for a large one: its position's message, 38 bytes, does not fit in 20), its
  characteristics found among all its services, and the notifications of its position
  (`1b7e8262-…`) and of its replies (`1b7e8273-…`: the battery, the model; PicoChess subscribes to
  the position's only) turned on, each by writing its client configuration right after its value
  (the value's handle + 1, as PicoChess does). The link is then a `BoardLink` of kind Chessnut,
  read with the same protocol as over USB (`femtochess-eboard-proto`'s `chessnut`): its messages
  written to `1b7e8272-…` with a response (as PicoChess writes them), a message longer than the MTU
  as a long write. After 3 s the reader asks for the model with one Bluetooth write
  (`41 01 15 31 01 00`) and repeats it every 3 s until the board answers. The parser joins
  notifications cut in two.
  The board's first 64 notifications are logged in hexadecimal, as a USB board's first chunks. A
  disconnection (the board switched off, out of range) is the link's loss: the reader looks for a
  board again, the USB port first. A board connected to its own app does not advertise, and is not
  found. The names and the UUIDs come from PicoChess (`eboard/chessnut/protocol.py`) and Chessnut's
  description of its boards' Bluetooth interface (github.com/chessnutech/Chessnut_eBoards).
- **Both roles at once**: NimBLE and the C6's controller are multi-role, so the Pegasus emulation
  advertises and serves a phone while the board is connected as a central's: a phone app (DGT's,
  through the emulation) can play on a Chessnut board. NimBLE keeps two connections
  (`CONFIG_BT_NIMBLE_MAX_CONNECTIONS`); the module's controller has its own limit (3 by ESP-IDF's
  default for the C6).
- **Other boards over Bluetooth** (not done): the Pegasus as a board would need a central to the
  same Nordic UART service, the developer key sent first, the USB e-board's protocol in the
  Pegasus's framing and its occupancy-only dump (a codec of the Pegasus's own, the occupancy-only
  game of `crates/eboard-reader`'s `sentio`, the promotion piece asked on the screen). Square Off would need
  its service's UUIDs and its protocol (none in PicoChess), the occupancy-only game, and the
  engine's moves sent for its arm to play. Millennium's ChessLink module over Bluetooth would need
  only its UUIDs (PicoChess has a Bluetooth transport for it): its codec is the USB one.
- **Memory**: static, 1.7 KB more of internal RAM and 0.5 KB of IRAM (NimBLE's code is in flash,
  `CONFIG_BT_NIMBLE_LOW_SPEED_MODE`). At run time: NimBLE's pools and buffers in PSRAM
  (`CONFIG_BT_NIMBLE_MEM_ALLOC_MODE_EXTERNAL`: its mbufs, 12 of 256 bytes and 24 of 320, its HCI
  event and ACL buffers, its connections, some 30 KB), its host task's 6 KB of stack, its queues and
  our interface's two message buffers (2 KB each) in internal RAM: some 12 KB. Step 19's line says
  how much each heap gave up meanwhile (roughly: other threads allocate too), and the `bluetooth:`
  report after it the stacks (`nimble_host` among the tasks).
