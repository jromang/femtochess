# Bring-up checklist

[Flash](https://github.com/jromang/femtochess/blob/main/boards/corep4x/README.md#flashing) (`cargo run --release` or `espflash flash --monitor …`) and read the log. Each step
logs `bring-up n/19 …`, `FAILED` or `skipped`; M5Stack's drivers and tools log their own lines in
between (`M5PM1`, `M5IOE1`, `i2c_bus_tools`, `i2c_bus` tags: addresses found and tried, versions,
each pin set and read back).

1. **I2C bus**: the addresses found, `0x32 0x6E 0x6F` and more (the others once their rails are
   up, step 10). `FAILED` or `nothing`: the bus itself; check SDA 11 and SCL 9, the pull-ups, a
   chip holding a line low.
2. **I/O expander M5IOE1**: its UID and firmware letter (`'A'` at 0x6F–0x76). `FAILED` with
   "rule violation"/I2C errors: its address and revision (the driver's log lists the addresses it
   tried); without it, steps 3, 7 and 9 are skipped and the card is mounted blind.
3. **Expander's first settings**: a failure names the pin; the driver reads each setting back.
4. **Power management M5PM1**: id, model, hardware, firmware, watchdog off and LED on. `FAILED`: it
   answers at 0x6E only after a wake-up; the driver retries after 800 ms and at 400 kHz.
5. **I2C bus scanned again**.
6. **M5PM1 interrupts** and what woke it ("power button", "5 V input plugged", or "first
   power-on").
7. **Rails**: then the USB-A port has 5 V (the e-board's port, #47), the LCD, audio and Grove
   rails are on, the amplifier off. A failure names the rail.
8. **Supply** reports independent `5VIN`, `5VINOUT` and `BAT` flags. A floating battery
   input can also set `BAT`. Check for the INA226 at 0x45 in step 10. During normal operation
   the battery thread logs the sensor identity once and a sample every 30 seconds. A low charge
   status pin and sustained negative current together indicate charging. Close any serial
   monitor before testing the transition to USB power. Reopening the console on the host
   can affect the result. Check that the Battery page stays open across the transition.
9. **LCD and touch panel**: the reset pulses done; the screen stays dark until step 15.
10. **I2C bus, rails up**: `0x18` (ES8311), `0x40` (ES7210), `0x58` (touch), `0x6A` (IMU) should be
    there now.
11. **SD card**: "none in the slot", or its name, size, clock and free space. If the card
    times out, returns an invalid response or reports a CRC error during initialization, the
    firmware retries after 200 ms and then 500 ms. Other errors return immediately.
    `FAILED` with a card in: `ESP_ERR_TIMEOUT` or `0x107` (no answer: its power, the L3B rail of step 3, or its
    pins). For `ESP_FAIL` with FatFs error 13 (`FR_NO_FILESYSTEM`), inspect the partition
    table and check the FAT32 or exFAT volume on a PC before changing it.
    Then the application's log says what it found on the card (preferences, openings,
    books, voices, ROMs, endgame tables, the engine built).
12. **Clock RX8130CE**: the date in its registers and what was done with it: "the system's time
    set from it" (the games are then dated), "it LOST its time (VLF set)", "STOPPED", or "never
    set (before 2026)"; then its flags, control register and backup control register before and
    after `initBat()` (bits 4 and 5 set after). `FAILED` with `ESP_ERR_NOT_FOUND`: no chip at
    0x32 in the scans of steps 1 and 5. A month off by one: a date the factory firmware wrote
    (see [The clock](drivers.md#the-clock)).
13. **LCD ST7102 (MIPI-DSI)**: 480×480 RGB565, 2 lanes at 700 Mbps, 24 MHz, 61.7 frames a
    second, LDO 3 at 2500 mV, and the two frame buffers' addresses; the driver logs `st7102:
    version: 1.0.0`. `FAILED` names the step and what to suspect: the LDO (channel 3 taken, or
    not this chip revision), the DSI bus (the PHY's PLL, the lane rate), the DPI panel (900 KB of
    DMA-capable PSRAM, the DMA channel, the pixel clock). The commands over DSI are not
    acknowledged: a dead link mostly passes here, and shows at step 15. `skipped`: no expander
    (step 2), so neither power nor reset.
14. **Touch panel CST3530**: the driver's lines (`CST3XX`: channels, resolution, 480 × 480
    expected, project, chip and firmware ids) and the interrupt line's level, "high (idle)".
    `first complete report` marks the first successful read, even with no finger down.
    On a bus error, `CST3XX` logs the address, TX or RX, register and SDA/SCL levels sampled
    after the transfer. Register `0xD0070000` selects a report and `0xD00002AB` acknowledges
    it. A NACK gets one retry, starting a failed read again at the first byte. Setup also
    retries a timeout once. During play a timeout or an exhausted retry leaves the finger
    and pending interrupt unchanged until the next poll (every 20 ms). The reader logs
    consecutive failures at powers of two and reports recovery. Run the fault tests from
    `boards/corep4x` with `cc -std=c11 tests/touch.c -o /tmp/test-touch && /tmp/test-touch`.
    `FAILED` at "its driver" with an I2C error: the chip does not answer at 0x58 (the line says
    whether 0x58 answered step 10's scan): its power (L3B, step 3), its reset (step 9). Then, at
    the first touch, "its interrupt works (GPIO 1)", or "a finger found without the interrupt":
    GPIO 1 is not seen (its pull-up, the pin), and the panel is read at every tick, which works.
15. **Backlight**: "the first frame drawn and shown in … (N frames sent since the LCD's start);
    backlight on": the screen lights with the FemtoChess knight, the right way up. The
    stages follow in the language of the preferences (tables, engine, openings, ROMs). The
    counter tracks all supported sets, including missing ones. The first live view replaces it.
    `ROM scan` logs the duration, cache hits and sets checked. A single FatFs directory walk
    reads sizes and timestamps. Each valid set contributes a 32-byte key to
    `engines/retro/femtochess.idx`. Its inputs include the set name and expected chip hashes.
    Only a changed index is written. Losing it or using a read-only card still allows play.
    The menu can be stale if a same-size replacement falls within FAT's two-second timestamp
    resolution. Starting a machine always verifies the actual bytes against the catalogue.
    With 423 archives on one CoreP4X, a full SHA-256 scan took 31.76 s. Two USB resets
    with the index took 280 and 279 ms for the scan. The game started 17.48 and 17.45 s
    after reset, down from 49.42 and 49.41 s on the same board and card before the change.
    All runs offered the same 425 programs, including Turochamp and MicroChess.
    Before it, the check: "the start screen … drawn in …,
    checksum …", to compare with the PC's (`cargo run --release -p femtochess-ui --example
    start_screen`): a different checksum is the drawing (Slint's build, the fonts), not the LCD.
    What else to suspect:
    - "the panel did not take it … (0 frames sent …)": the DPI's DMA does not run (the panel's
      set-up, the DPI clock).
    - Dark: the backlight (the expander's PWM on IO9, step 2), or the panel not lit (its power and
      reset, step 9; its initialisation sequence; `init_in_command_mode`, which the driver's
      README suggests when the panel stays dark).
    - Black, white or noise, the backlight on: the lanes or the lane rate (700 Mbps), the
      pixel clock.
    - Stripes, the image shifted, rolling or torn: the porches and sync widths, the pixel clock.
    - Red and blue swapped: the RGB order (`LCD_COLOR_SPACE`, the sequence's `MADCTL`).
    - Upside down or mirrored: `display::UPSIDE_DOWN` (the frames and the touches together), the
      sequence's `MADCTL` (0x36, `0b11`).
    - "can't fetch data from external memory fast enough, underrun happens" (a blue screen):
      PSRAM's bandwidth, with an engine at work.
    - Touches in the wrong place (mirrored, or at the opposite corner): the touches' turn
      (`touch.rs`) against the frames'.

    ESP-IDF's `esp_lcd_dpi_panel_set_pattern` (colour bars from the DSI host, without the frame
    buffers) tells the link from the frame buffers.
16. **USB host (USB-A port)**: "the high-speed controller and its PHY; drivers CDC-ACM, CP210x,
    CH34x, FTDI, HID; the port's 5 V on (step 7); 7 known e-boards; eFuse USB_PHY_SEL 0 or 1"
    (which socket USB-Serial-JTAG is on; not this port's concern). `FAILED` names the stage: the
    USB host library on the high-speed controller (its PHY, its interrupt), or the CDC-ACM driver;
    then the e-board is left out (no link: the board is lost from the start) and the boot goes on.
    "no HID": Chessnut boards are not seen, the rest works. "the port's 5 V NOT switched on": step
    7's USB-A rail failed, a bus-powered board stays dark.

    Then, the e-board (`femtochess_usb` and `e-board` lines, then the application's `board`
    lines). The USB e-board plugged, at the boot or later:
    - `attached: address 1, full speed, 04d8:000a (device …), class 02/00/00, 2 interface(s), … mA,
      "…" "…", serial "…"`: the device's own descriptors, its strings as it reports them;
    - `e-board: USB e-board opened: … declares … mA; CDC-ACM: line 9600 8N1 done, DTR on, RTS on
      done, read back 9600 8N1` (a line request "not supported by its driver" means the device
      has no line coding: harmless for a native CDC-ACM board);
    - `e-board: the supply with it plugged: 5 V input … mV, 5 V port … mV …`: against step 8's,
      the drop the board's current causes;
    - `board: connected, "…"` (its trademark) and `board: its pieces rnbqkbnr/pppppppp/8/8/…`:
      the first board dump, its eighth rank first; the screen shows the board.

    Unplugged: `e-board: USB e-board unplugged`, `board lost: board disconnected`, then
    `detached: address 1, 04d8:000a` when the devices are next looked at; plugged again: a new
    `attached` line (another address), the board opened again, `board: connected`. The drop seen
    on Linux 3 s after plugging, if it happens here, looks the same within a few seconds.

    The other boards (`crates/platform/src/usb.rs`), each opened, then read with its protocol;
    what it sends first is logged (`e-board: … sent … bytes: … |…|`), to compare with what
    PicoChess's code expects:
    - **Chessnut** (`2d80:80xx`–`86xx`): `HID interface n of address …` for each of its HID
      interfaces, `e-board: Chessnut board opened: … HID interface n (subclass 0, protocol 0),
      report descriptor … bytes, usage page 0xff00`; an interface of another page is logged and
      left. The reader logs the HID output report IDs and asks for real-time reporting
      (`21 01 00`). Report `43` selects Move lights. Other boards use regular lights (`0a`).
      This avoids the Bluetooth model query that the Air rejects over USB. Look for `sent`
      lines of `01 24 …` or `01 3d …` (its position), then `board: connected, "Chessnut board"`
      and the pieces. A board supporting battery queries is polled every 3 s (`2a 02 …` on an Air).
      The engine's move lights its two fields. If "no HID interface of usage page 0xff00
      announced yet" persists, check the interface lines for the usage pages the driver found.
    - **Certabo** (`10c4:ea60`, a CP210x): `CP210x: line 38400 8N1 done, DTR off, RTS on done,
      read back 38400 8N1`, `the reader probes for Certabo board, then Millennium ChessLink`, then
      its text lines (`:… \r\n`, readable in the log's text column), `board: probe: Certabo board
      answers`, `board: connected, "Certabo board: calibrating, …"`: the board's lights show the
      starting position's four ranks (and d3, d6); set the pieces up (the extra queens on d3 and
      d6 if you have them): `board: Certabo: calibrated, 32 pieces known` (34 with the queens),
      `board: connected, "Certabo board"`, then the pieces once the plain starting position
      stands. A board that acknowledges lights with `L` has single lights, with `D` RGB ones;
      until it has said, each lights' command goes both ways, 0.4 s apart. A board of 8 numbers
      a line senses occupancy only (`Certabo-compatible board without piece recognition`).
    - **DGT via FT232** (`0403:6001`). Look for `FTDI: line 9600 8N1 done`, then
      `board: probe: e-board answers at 9600 baud`, `board: connected` and `board: its pieces`.
    - **Millennium ChessLink** (`0403:6001` or `0403:6015`, FTDI). At 38400 8N1 with
      DTR off and RTS on, the module says nothing until asked. After 2 s of listening
      the reader sends `V` (`d6 b5 b6`, odd parity). The board answers
      `v…` (`board: probe: Millennium ChessLink answers`), then `board: connected, "Millennium
      ChessLink 01.10"` (its version), its settings read back (`setting 01 is 30`: a scan every
      100 ms), the pieces. Its 81 lights blink around the engine's move's fields.
    - **A CH340/CH341 converter** (`1a86:…`): opened at 9600 8N1, probed as an e-board (its
      trademark asked for); one that never answers: `board lost: no answer as e-board yet`.
    - **Another device**: `e-board: vvvv:pppp "…" "…" at address …: not a known e-board`, and at
      the boot the screen's "the USB device vvvv:pppp is not a known e-board": add its IDs to the
      table, with its transport and settings.

    What to suspect when the board is not seen:
    - No `attached` line: the 5 V (step 7, and the board's own lights if it has any), the cable,
      the PHY (step 16); ESP-IDF's USB tags (`ENUM`, `HUB`, `USBH`) log the enumeration's errors
      (`ENUM: … FAILED`: its descriptors unread: the cable, the power, a slow device).
    - A hub: `External Hubs support disabled, Hub device was not initialized`: plug the board
      straight into the USB-A socket.
    - `attached` but `could not be opened`: the driver's lines (`cdc_acm`: "Could not open
      required interface as CDC": its descriptors are not CDC-ACM at interface 0).
    - Opened, but no `board: connected`: it did not answer the trademark request: its line
      (DTR, RTS, the speed), its firmware.
    - Lost and back again and again: its power (the supply line with it plugged; a 5 V input
      well under 4.75 V), the cable; measure the port with a USB tester.
    - A reset or an assertion of the USB stack on unplugging: the library's version (1.6.1; the
      factory firmware's 1.4.1 to compare).
17. **Sound (ES8311, I2S)**: "ES8311 at 0x18, chip 0x83 0x11 version …; I2S 0 at 24000 Hz, 32-bit
    stereo slots (Philips), MCLK 6.144 MHz (256 ×), BCLK 1.536 MHz, pins MCLK 2, BCLK 6, WS 4,
    data 3; DMA 6 × 256 frames (64 ms); volume 80; registers 01=3F 02=00 05=00 09=10 0D=01 12=00
    13=10 31=00 32=B2; the amplifier off until the first sound". Those registers are what the
    ES8311's driver writes: MCLK as its clock and every clock on (01), no pre-divider nor
    multiplier (02) nor DAC divider (05) for 6.144 MHz at 24 kHz, 32-bit I2S input (09), powered
    up (0D), DAC on (12), output driver on (13), not muted (31), the volume (32: −6.4 dB, the
    driver's −10 dB less its default board gain of −3.6 dB). Before it, `esp_codec_dev`'s own
    lines: `ES8311: Work in Slave mode`, `I2S_IF: STD: TX, data_bit: 32, slot_bit: 32, … slot_mode:
    STEREO`, `I2S_IF: STD: TX, sample_rate_hz: 24000, mclk_multiple: 256`, `Adev_Codec: Open codec
    device OK`.
    - `FAILED` at "the codec's identity": nothing answers at 0x18 (the line says whether 0x18
      answered step 10's scan): the audio chips' power (the expander's IO1, step 7), the L3B rail
      (step 3). Another chip id than 0x83 0x11: another chip at 0x18.
    - `FAILED` at an I2S step: the pins (GPIO 2 to 6 taken by another driver), port 0 taken, or
      no internal RAM for the DMA (12 KB).
    - `skipped` without the expander: the audio chips would have no power.

    Then what to hear. A normal boot is silent; the first sound is the application's (a game's
    cue or a move said, when the sounds are on), with `sound: the amplifier switched on for the
    first sound, … ms after the codec's start` (500 ms at least), and `sound: the amplifier
    switched off after 2 s of silence` after it. Built with the test sound (`cargo build
    --release --features test-sound`), `sound: the test sound queued (an A, 440 Hz, 600 ms)` at
    the boot, and about half a second after step 17 an A for 600 ms: a tuner app on a phone should
    read A4 (440 Hz). What to suspect:
    - Nothing, though the amplifier's line says it switched on: the amplifier (its enable is the
      expander's IO3; the 5 V it runs from), the loudspeaker's connector; MCLK (GPIO 2: without
      it the ES8311 answers on I2C but its DAC does not run); the codec's data (GPIO 3; the
      factory firmware's crossed pins: GPIO 5 is the ES7210's); BCLK and WS (GPIO 6 and 4).
    - "the amplifier could not be switched on": the expander's error names the cause.
    - Another note than A4: another rate than 24 kHz reaches the DAC (D4, 293 Hz: 16 kHz; A5:
      48 kHz): MCLK's multiple (256), the registers 02 and 05 against the values above.
    - Noise or distortion: the slots' width against the codec's word length (09 = 10: 32 bits),
      the format (Philips); too loud and clipping: the volume (80).
    - Clicks or gaps within a sound: the thread starved (it is at priority 7) or the I2S
      interrupt held off while the flash is written (the game kept in the NVS after each move):
      more DMA buffers, or `CONFIG_I2S_ISR_IRAM_SAFE`.
    - A pop as the amplifier switches on or off: longer delays (`AMPLIFIER_START`, `DAC_SETTLE`
      in `src/audio.rs`).
    - A hiss that never stops: the amplifier was not switched off (its line).

18. **C6 module and Wi-Fi (ESP-Hosted, SDIO slot 1)**: logged after step 17 (the module was
    brought up meanwhile, from step 3 on; ESP-Hosted's own lines come in between, tags `H_API`,
    `transport`, `sdio_wrapper`, `H_SDIO_DRV`, `rpc_*`): "reset on GPIO 42, the link up 2.1 s
    after; ESP-Hosted 2.13.1 here, 2.x.y on the module (esp32c6 (chip id 13), "…" …, ESP-IDF …,
    built …): compatible (the same major and minor versions); Wi-Fi started, station MAC
    xx:xx:…; a scan: N access points, the strongest at −NN dBm on channel C; mDNS, SNTP; N s in
    all". Then `network:` lines: the heap and every task's stack (ESP-Hosted's `sdio_*`, lwIP's
    `tiT`, `sys_evt`, `mdns`). What to suspect:
    - `FAILED: no answer from the module … after its reset on GPIO 42`, with ESP-IDF's
      `sdmmc_init_ocr: send_op_cond (1) returned 0x107` and ESP-Hosted's `card init failed` (then
      `card init failed even after slave reset`): the module is not there or not powered (it is
      fitted on the CoreP4X's SDIO connector; the L3B rail, step 3), its reset line (GPIO 42: the
      factory firmware's `esp_hosted_manual_reset()`, low 100 ms then high), the SDIO lines (CLK
      43, CMD 44, D0–D3 45–48, and the external pull-ups SDIO needs on CMD and D0–D3, 51 kΩ by
      ESP-Hosted's `docs/sdio.md`: the factory firmware sets no internal pull-up either, so the
      boards must have them; a bent pin, a module badly seated), the clock (40 MHz:
      `CONFIG_ESP_HOSTED_SDIO_CLOCK_FREQ_KHZ` at 20000 to try a slower one).
    - The card initialised (`Card init success`), then `Not able to connect with ESP-Hosted slave
      device` every 10 s, and `not up 12 s after its start`: the module answers SDIO but its
      firmware does not speak ESP-Hosted's SDIO protocol (another firmware, or ESP-Hosted's in SPI
      or UART mode), or not in the host's mode (`SDIO mode mismatch`: the host is in streaming
      mode, which takes a module in either).
    - `Identified slave [..] != Expected [esp32c6]` and a restart: another module than the C6
      (`CONFIG_SLAVE_IDF_TARGET_*`).
    - `MISMATCH` in the versions (ESP-Hosted's `Version mismatch` warning): it may still work; if
      requests time out (`rpc_core`: `Response not received`), the host's ESP-Hosted pinned to the
      factory firmware's 2.12.9 (`Cargo.toml`), or the module's firmware updated (not done by this
      firmware: see [The C6 module and the
      network](drivers-network.md#the-c6-module-and-the-network)).
    - `the link is up …, but the module's Wi-Fi did not start`: the module's firmware without
      Wi-Fi, or requests the module does not know (the versions).
    - `a scan: NOTHING in range`: the antenna (the module's own, on its edge: the case or a metal
      surface over it), or the module's radio; `a scan FAILED`: the module busy (it is tried three
      times).
    - `NO mDNS` / `NO SNTP`: the computers of the network are not found / the clock is not set;
      the rest works.

    Then, in the application's log, Wi-Fi (`wifi:` lines, and the Wi-Fi service's): with a
    network remembered, `wifi: joined "…" on channel C`, `wifi: address 192.168.…`, then `clock:
    set from the network's time, …` within a few seconds (the clock chip and the games' dates).
    Without one, Settings › Wi-Fi opens the board's network: `wifi: the board's network
    "FemtoChess-XXXX" on channel C, at 192.168.4.1`; a phone that joins it (`wifi: a phone joined
    the board's network`, `wifi: a phone got 192.168.4.2 …`) should open the set-up page by
    itself (else `http://192.168.4.1/`), list the networks, and join the chosen one. What to
    suspect:
    - The board's network not seen by the phone: the access point's start (`the access point's
      start was not reported`), the channel (12 or 13 are not used by the access point; a phone
      that only sees 5 GHz).
    - The phone joins but no page: the captive DNS (port 53) or the page (port 80) did not open
      (the Wi-Fi service's `wifi: no page` line), or the phone keeps its mobile data (open
      `http://192.168.4.1/`).
    - Joining fails with "wrong password" (reasons 14, 15, 202, 204) though it is right: a
      WPA3-only network (SAE), or protected management frames required; "not found" (201): the
      network on channel 12 or 13 (scanned passively until a network gives the country), hidden,
      or out of range; incompatible Wi-Fi security (210, 211): check for WEP or Enterprise authentication.
    - `address` never comes after `joined` ("no address"): the network's DHCP server.
    - The phone dropped from the board's network as the board joins: the network is on another
      channel and the radio has one: the access point follows the station (expected; the page
      shows the result when the phone comes back).
    - HTTPS (the Lichess sign-in, a game): `https: the first request (lichess.org): 200 in …;
      while its connection is open, internal RAM … KB less, PSRAM … KB less`; an error naming the
      host and `ESP_ERR_HTTP_CONNECT` or an mbedTLS code (`esp-tls`, `esp-x509-crt-bundle` lines):
      the network's DNS, the certificate bundle (`CONFIG_MBEDTLS_CERTIFICATE_BUNDLE_DEFAULT_FULL`;
      certificates' dates are not checked, `CONFIG_MBEDTLS_HAVE_TIME_DATE` off, so the clock does
      not matter), TLS 1.2 (1.3 is off), PSRAM for mbedTLS.
    - A computer of the network not found: mDNS (multicast blocked by the network: "client
      isolation" on guest networks), the bridge's announcement (`_femtochess-uci._tcp`).
    - Improv (the installer's "Connect to Wi-Fi" right after flashing): `improv: Improv Serial on
      the USB console …` at the start; the installer then says the board is ready, and its
      networks list comes from a scan. Not offered by the installer: the console's driver
      (`improv: no USB-Serial-JTAG driver`), the debug USB-C socket (USB-Serial-JTAG is on it with
      `USB_PHY_SEL` = 1).
19. **Bluetooth LE (NimBLE over ESP-Hosted's HCI)**: logged after step 18 (the module's start told
    its features before, among ESP-Hosted's lines: `transport: Features supported are: * WLAN, -
    HCI over SDIO, - BLE only`; and `vhci_drv: Host BT Support: Enabled`): "the module's controller
    started, NimBLE in sync 0.2 s after; our address xx:xx:xx:xx:xx:xx (public); the controller:
    Bluetooth 5.x (HCI n, revision 0x…; LMP n, subversion 0x…), Espressif; MTU 256 preferred;
    advertising as "PCS-REVII-081500" (the Pegasus emulation, the Nordic UART service); Bluetooth
    boards: Chessnut board, looked for 3 s every 10 s while no board is connected; about N KB of
    internal RAM and N KB of PSRAM taken; N s in all"; then the `bluetooth:` heap and stacks
    (`nimble_host` among the tasks) and `capabilities: … ble: true`. What to suspect:
    - `skipped (no link to the C6 module (step 18))`, or `(the C6 module not up in time (step
      18))`: step 18's link.
    - `FAILED: the module's controller did not start (ESP-Hosted's request to initialise it: …)`:
      the module's firmware has no Bluetooth (its features line has no "HCI over SDIO"), or its
      ESP-Hosted is older than 2.5.2 and does not know the request (`rpc_core: Response not
      received`, the versions of step 18). The fix is the module's firmware ([Bluetooth
      LE](drivers-network.md#bluetooth-le)).
    - `FAILED: … NimBLE not in sync with it 5 s after its start (N resets, the controller not
      answering)`, with `femtochess_ble: NimBLE reset (reason 19: the controller did not answer)`:
      HCI does not cross the link: the module's firmware with Bluetooth, but its HCI elsewhere (on
      UART pins, `CONFIG_BT_LE_HCI_INTERFACE_USE_UART`), or ESP-Hosted's HCI transport (its
      `vhci_drv` lines). NimBLE keeps trying; if it gets there later (`femtochess_ble: in sync
      with the controller again`), Bluetooth comes at the next start.
    - `FAILED: no memory for NimBLE's buffers` or `NimBLE's port`: internal RAM or PSRAM (the
      `network:` report before it).
    - `advertising FAILED (…, NimBLE error n)`: NimBLE's error codes (`host/ble_hs.h`); no Pegasus
      emulation, the boards still work.

    Then a phone app on the Pegasus emulation. DGT's app on iOS (it worked with the simulator on
    2026-12-12, with this name and the same emulation): with an e-board on the USB-A port, the app
    lists `PCS-REVII-081500` among the boards; choosing it logs `femtochess_ble: a phone connected:
    xx:… (random), interval … ms`, `the phone's MTU: …` (iOS asks for 185 or more), `the phone
    subscribed to the notifications`, then the application's `phone app connected` and `phone app
    unlocked the board` (the developer key); the app shows the board's pieces, a move on the board
    goes to the app, and the app's moves appear on the screen (the arrow) and in the voice. Leaving
    the app: `the phone disconnected (reason 0x213)`, `phone app disconnected`, and the board
    advertises again. The other apps (not tried yet): Chess.com on Android,
    White Pawn, Chess for Android; for each, whether it lists the board, connects, unlocks it and
    gets its pieces (the same lines). What to suspect:
    - Not listed: the advertising (step 19's line); an app that scans passively sees the
      advertisement only (the service's UUID without the name, which is in the scan response); a
      phone's cache of an earlier name for the address (iOS: forget the device, or turn Bluetooth
      off and on).
    - Listed, but the connection drops at once or after a while: the disconnection's reason
      (0x208: the link's supervision timed out, the radio; 0x213: the phone left; 0x23e: the
      connection did not establish); the coexistence with Wi-Fi (try with the Wi-Fi idle, no
      online game); the module's antenna.
    - Connected, but no `subscribed`: the app looks for other characteristics, or a cached GATT
      table (forget the device).
    - Messages cut or missing: the MTU's line; `bluetooth: N bytes to the phone not sent (NimBLE
      error 6)`: NimBLE's buffers (more mbufs, `CONFIG_BT_NIMBLE_MSYS_*`); `bluetooth: N bytes
      received found no room`: the application read too slowly.
    - The app asks to pair, and fails: pairing is "Just Works" without bonding; an app that needs a
      bond is not supported yet.

    A Chessnut board over Bluetooth (no board on the USB-A port; the Chessnut switched on, not
    connected to its own app): within 10 s, `e-board: "Chessnut Air" found over Bluetooth at …,
    −NN dBm; connecting`, `femtochess_ble: the board connected: …`, `e-board: "Chessnut Air"
    connected over Bluetooth: MTU N, its notifications on`, then `e-board: Chessnut board
    (Bluetooth) sent 38 bytes: 01 24 …`, the reader's `board: connected, "Chessnut board"`, `board:
    Chessnut board: not a Move (one light per field)` and the pieces; the engine's move lights its
    two fields. Switched off: `femtochess_ble: the board disconnected (reason 0x208)`, `e-board:
    "Chessnut Air" disconnected over Bluetooth`, `board lost`, and the search again. What to
    suspect:
    - Never found: its advertised name (it must hold `Chessnut`), the board connected to its own
      app, the scan's share of the radio.
    - `… not found among its characteristics`: another model with other UUIDs.
    - `its position's notifications not turned on`: its client configuration elsewhere than right
      after the value (then to be found by its descriptors).
    - Positions in two parts, or none: the MTU (its line), the parser's (`sent` lines in two).
    - `refused a command over Bluetooth`: a request this model does not know (the Move's to an
      Air): harmless.
    - With a phone on the Pegasus emulation at the same time: both connections in the log; if the
      second fails (`the connection did not come up`, status 0x…), the module's controller limits
      its roles: one at a time is then the rule.
