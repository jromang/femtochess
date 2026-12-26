# Credits

The bring-up (`src/board.rs`: its order, the expander's and the power management chip's pins, the
delays) and the SD card's settings (`src/sdcard.rs`) follow M5Stack's factory firmware for the
CoreP4X, github.com/m5stack/M5CoreP4X-UserDemo (`components/m5_corep4_component`,
`components/otool_esp_component/otool_sd`, `main/main.cpp`). `components/m5stack_chips/` holds
M5Stack's M5PM1 and M5IOE1 drivers, and `components/m5stack_tools/` the same firmware's
`i2c_bus_tools` and `rx8130_tools`, as published, each with its `LICENSE`. All under the MIT
licence:

> Copyright (c) 2025–2026 M5Stack Technology CO LTD; 2025 exia (`i2c_bus_tools` and the
> factory firmware's tools); 2025 ESP-IDF Community (`rx8130_tools`)
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software
> and associated documentation files (the "Software"), to deal in the Software without
> restriction, including without limitation the rights to use, copy, modify, merge, publish,
> distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
> Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or
> substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
> BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
> NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
> DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

`espressif/i2c_bus` (Espressif's esp-iot-solution, Apache-2.0) comes from Espressif's component
registry at build time; it is not in this repository.

`components/m5stack_display/` holds the same firmware's LCD and touch panel drivers, each with
its `license.txt`. FemtoChess modified the touch driver's I2C error handling and its
`CMakeLists.txt`, which says what it leaves out. Both drivers use the Apache License 2.0.
`esp_lcd_st7102` (Copyright 2024 Espressif Systems
(Shanghai) CO LTD, adapted by M5Stack, with M5Stack's initialisation sequence for the CoreP4X's
panel) and `esp_lcd_touch_cst3xx` (Copyright 2015–2024 Espressif Systems (Shanghai) CO LTD, 2025
Waveshare, extended by M5Stack). `femtochess_display/shim.c`, ours, follows the factory firmware's
`lcd_init()` and `touch_init()` (MIT, above). `espressif/esp_lcd_touch` (Espressif's esp-bsp,
Apache-2.0) and `espressif/cmake_utilities` (Apache-2.0) come from Espressif's component registry
at build time.

The USB host stack comes from Espressif's component registry at build time, under the Apache
License 2.0 (Copyright 2015–2026 Espressif Systems (Shanghai) CO LTD): esp-usb's `usb` (the USB
host library), `usb_host_cdc_acm`, `usb_host_cp210x_vcp`, `usb_host_ch34x_vcp`, `usb_host_ftdi_vcp`
and `usb_host_hid`. `components/femtochess_usb/shim.c`, ours, installs the library as the factory
firmware does (MIT, above) and opens the serial devices as ESP-IDF's CDC host example does
(Apache-2.0).

`esp_codec_dev` (esp-adf's, Copyright 2023–2026 Espressif Systems (Shanghai) CO LTD) comes from
Espressif's component registry at build time, under the Apache License 2.0.
`components/femtochess_audio/shim.c`, ours, sets the codec up as the factory firmware's audio
tools do (`otool_audio`, Copyright 2025 exia, MIT, above).

The network's components come from Espressif's component registry at build time, under the
Apache License 2.0 (Copyright 2015–2026 Espressif Systems (Shanghai) CO LTD): `esp_hosted`
(esp-hosted-mcu), `esp_wifi_remote` with `wifi_remote_over_eppp`, `eppp_link` and
`esp_serial_slave_link`, and `mdns`. `components/femtochess_net/shim.c`, ours, resets the C6 module
as the factory firmware's `esp_hosted_manual_reset()` does (`m5_corep4_component.cpp`, run by
`start_esp_hosted_reset_task()` of `main/tools.cpp`; MIT, above). The use of `esp-idf-svc`'s Wi-Fi
over `esp_wifi_remote` follows github.com/lilidm-lab/ESP32-P4-JC4880P443C, from which no code is
taken.

Bluetooth LE's host is ESP-IDF's NimBLE, built with ESP-IDF (not in this repository): Apache Mynewt
NimBLE, Copyright 2015–2022 The Apache Software Foundation, modifications Copyright 2017–2022
Espressif Systems (Shanghai) CO LTD, under the Apache License 2.0 (with parts under the 3-clause
BSD licence: tinycrypt, FreeBSD's `queue.h` and the mbufs' origin; its `NOTICE` and `LICENSE`).
ESP-Hosted's HCI transport is part of `esp_hosted` (above). `components/femtochess_ble/shim.c`,
ours, starts the module's controller and NimBLE in the order of ESP-Hosted's example
`host_nimble_bleprph_host_only_vhci` (Apache-2.0), and finds, connects and subscribes to a Chessnut
board as PicoChess's Bluetooth transport does (`eboard/ble_transport.py`, GPL-3.0, itself from
python-mchess); the Chessnut boards' Bluetooth names and UUIDs (`crates/eboard-proto`'s `chessnut`)
come from PicoChess (`eboard/chessnut/protocol.py`) and Chessnut's description of its boards'
Bluetooth interface (github.com/chessnutech/Chessnut_eBoards).

The e-boards' USB IDs and serial settings (`crates/platform/src/usb.rs`) come from PicoChess
(github.com/JohanSjoblom/picochess, GPL-3.0: `dgt/board.py`, `eboard/certabo/usb_transport.py`,
`eboard/chesslink/chess_link_usb.py`, `eboard/citrine/board.py`), Chessnut's EasyLinkSDK
(github.com/chessnutech/EasyLinkSDK, MIT), cer2nut (github.com/gkalab/cer2nut, GPL-3.0), HIARCS's
ChessLink driver page and the developer's own board, as each entry says. The boards' protocols
the reader speaks (`crates/eboard-proto`'s `certabo`, `chesslink`, `chessnut`;
`crates/eboard-reader`'s `debounce` and `sentio`) are ported from PicoChess's `eboard/` (GPL-3.0), partly from Dominik
Schlösser's python-mchess (MIT), checked against Chessnut's EasyLinkSDK and the ChessLink
protocol's description (python-mchess's `magic-board.md`).
