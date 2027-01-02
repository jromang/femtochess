# Drivers: screen, USB host and sound

## The screen

`src/ffi/lcd.rs`, `src/display.rs` and `src/touch.rs`, over `components/m5stack_display/`, as the
factory firmware's `lcd_init()` and `touch_init()` with the values of its
`m5_corep4_component.h`:

- **The LCD**: the MIPI DSI PHY powered by the chip's LDO channel 3 at 2500 mV; the DSI bus with
  2 data lanes at 700 Mbps; the commands through the DBI interface (8-bit commands and
  parameters); the DPI panel, 480 × 480 in RGB565, its pixel clock 24 MHz from the default source
  (PLL_F240M), its timings hsync 2, back porch 40, front porch 40, vsync 4, back porch 8, front
  porch 200 (562 × 692 with the blanking: 61.7 frames a second), in burst mode with sync pulses
  (ESP-IDF v6.1's only mode, a setting since v6.1.1), two frame buffers in PSRAM; the
  ST7102's driver with M5Stack's initialisation sequence in video mode (the DPI's stream started
  before the sequence), RGB order, 16 bits a pixel, its reset by command (its reset line is the
  expander's, step 9); display on. The frame buffers start black, the backlight off.
- **Feeding the panel** (#153): Slint draws straight into the DPI driver's frame buffers. The
  driver streams one to the panel without pause; Slint draws into the other with its swapped
  buffers (`RepaintBufferType::SwappedBuffers`: only what changed since that buffer was last
  drawn, this frame's changes and the previous one's), which is then shown from the end of the
  frame being sent (`esp_lcd_panel_draw_bitmap` given the driver's own buffer copies nothing: it
  writes the cache back and points the DMA at it). Drawing into a frame of our own and copying what
  changed through the 2D DMA (`esp_lcd_dpi_panel_enable_dma2d`, ESP-IDF v6.1's and v6.1.1's form
  of `use_dma2d`) would take a third frame (450 KB more), the copy's PSRAM traffic, and would tear
  unless both frame buffers were kept as well. No tearing here: a buffer is shown only once drawn,
  and drawn only once the DMA has left it (two frame ends after the switch, `Lcd::wait_frames`;
  the application's tick, 50 ms, leaves time for three). What remains: while the DMA's interrupt
  is held off by a flash write (the NVS's game in progress, after each move; the factory firmware
  is the same), the DMA restarts late and a frame may be missed, or underrun (the driver logs it).
  `CONFIG_LCD_DSI_ISR_CACHE_SAFE` would keep it running (our callback is in IRAM for it) at the
  cost of the driver's interrupt code in IRAM.
- **Orientation**: the factory firmware turns its UI by 180° (`set_lvgl_rotation(
  LV_DISPLAY_ROTATION_180)`, LVGL turning each frame in software), over the initialisation
  sequence's own `MADCTL` (0x36 = `0b11`). Slint draws each frame turned by 180°
  (`display::UPSIDE_DOWN`), at no cost; turned, a few glyphs' pixels round differently, so the
  boot's check frame is drawn the right way up, for its checksum to be the PC's. The touches are
  turned the same way: the driver mirrors x and y (`x_max − x` on 480), then they are turned as
  LVGL turns its pointer (`479 − x`): together, the chip's own coordinates less one. If the screen
  reads upside down, `UPSIDE_DOWN` turns both the frames and the touches.
- **The touch panel**: read on a thread of its own (`touch`), every 20 ms when its interrupt says
  it has a report, and at every turn while a finger is down; until its interrupt has announced a
  finger put down, at every turn, so that it works even without it (the log says which). Its
  touches wait in a channel for the application's loop, which gives them to the window at its
  next tick. The panel tells only where its finger is now: read by the loop itself, a tap that
  began and ended within one of the loop's ticks left nothing to read, and ticks of 100 to 300 ms
  happen (Gaia's thread started with a game, the opening tree read on the card for the tutor, a
  game saved; under esp-emu, whose taps last 150 ms, a tap made during a game's start was lost,
  and a Hint tapped in the tutor's run never asked for a hint). Its first finger, as the factory
  firmware's LVGL port: pressed, moved, released (then the pointer gone, as on a touch screen),
  in the window's coordinates (the scale is 1), so that a tap, a long press and a drag reach the
  sliders and the lists. Each I2C transaction gives up after 100 ms.
- **Memory**: the two frame buffers take 900 KB of PSRAM (2 × 480 × 480 × 2 bytes, the design's
  budget); there is no frame of ours besides (without the LCD, one of 450 KB). Slint's tree of the
  screens takes 444 KB more, in PSRAM as all of Rust's heap ("Rust's heap in PSRAM first", in
  [The engines: memory, stacks and load times](memory.md#the-engines-memory-stacks-and-load-times)).

## The USB host and the e-boards

`src/usb.rs` and `components/femtochess_usb/shim.c`.

- **The USB host**, as the factory firmware installs it: the USB host library on the high-speed
  controller (`peripheral_map = BIT0`, "ESP32-P4 USB-A 2.0 host uses HS DWC/UTMI" in its source),
  its PHY set up by the library, a level 1 interrupt, and a task serving the library's events
  (`usb_host_lib_handle_events()`, every device freed when all are). Its 5 V is the expander's
  IO2, switched off and on at step 7. Differences: the task is pinned to the first core at
  priority 10 (the factory firmware's has none, at 2), above the application (5) and the reader
  (6); the class drivers' tasks at 11 (ESP-IDF's CDC example puts them just above the library's);
  per-client handling (`CONFIG_USB_HOST_CLIENT_EVENT_HANDLING_PER_CLIENT`) keeps the
  CDC and HID background tasks responsible for their own events. The host library
  includes the disconnection fixes missing from the factory firmware's 1.4.1.
  The DMA buffers stay in internal RAM (the library's
  default: the CDC buffers are small; the factory firmware moves them to PSRAM for its camera and
  USB stick). External hubs are not supported (`CONFIG_USB_HOST_HUBS_SUPPORTED`, off by default):
  a board must be plugged straight into the USB-A socket. The other host port, the USB-C host on
  GPIO 24/25, is not used.
- **The drivers**: CDC-ACM (the USB e-board's own chip), Silicon Labs' CP210x, WCH's CH34x and
  FTDI's chips (the three open their devices through the CDC-ACM driver, with their own line and
  modem line requests, through their C functions), and HID. Espressif's `usb_host_vcp` service is
  not used: it is C++ that needs C++ exceptions (`CONFIG_COMPILER_CXX_EXCEPTIONS`, off), for what
  is a switch on the VID in `shim.c`.
- **The devices**: every device attached is logged by `shim.c` with its descriptors (address,
  speed, VID:PID, device release, class, interfaces, the current its configuration declares,
  manufacturer, product, serial number), and each HID interface the HID driver finds. The first
  device the platform's table knows is opened; a device it does not know is logged once ("not a
  known e-board").
- **The table** (`crates/platform/src/usb.rs`, each entry with its source): the USB e-board
  `04d8:000a` (CDC-ACM, 9600 8N1, DTR and RTS on, as PicoChess and Linux open it); Chessnut boards
  `2d80:8000`–`86ff` (HID, the interface of usage page 0xFF00, Chessnut's SDK); Certabo
  `10c4:ea60` (CP210x, 38400 8N1, DTR off). CH340/CH341 converters `1a86:7522`, `7523` and
  `5523` use the e-board's line. These USB IDs identify the converter. The reader probes for
  Certabo and ChessLink on CP210x and for the e-board on CH34x.
- **FTDI discovery**. The FT232 (`0403:6001`) opens at 9600 8N1 with DTR and RTS on.
  The reader sends `0x42` and waits up to one second for a complete 64-square DGT board dump.
  On timeout it switches to 38400 8N1 with DTR off and RTS on. The FT-X (`0403:6015`)
  starts at this step. Both then try ChessLink and Certabo, followed by Saitek OSA at
  1200, 9600, 4800 and 2400 baud. An unanswered round restores the original line before retrying.
- **The link** (`UsbLink`, the platform's `BoardLink`): what a device sends is copied by the
  drivers' callbacks into a message buffer (a USB transfer or a HID report each, 2 KB in all), the
  only work done in the drivers' tasks; the reader reads it, 20 ms at a time. Writes: a serial
  link's bytes (2 s at most), or a HID output report (`SET_REPORT`, the first byte its report ID,
  as hidapi takes it). The link says which board it is (`BoardLink::kind`) and, when its IDs are a
  USB-serial chip's own, which boards to probe for (`BoardLink::probe`, from the table): the
  application's reader (`femtochess_eboard_reader`) speaks each board's protocol
  (`femtochess-eboard-proto`: the e-board's; Certabo's, ChessLink's and Chessnut's, ported from
  PicoChess, #138), probes the uncertain ones as PicoChess does (it listens 2 s, a Certabo talks;
  then asks a ChessLink for its version, an e-board for its trademark), and sends the lights the
  application asks for (the engine's move, a board shown wrong, the hint) in the board's own way.
  The firmware has nothing to do for it: the protocols are the same code as on the PC. `UsbLink`
  logs what a board other than the e-board sends (its first 64 chunks in hexadecimal and as text,
  then a count every 10 s), until real boards have confirmed their protocols. Only a converter not
  yet identified (a CH340 that answers no probe) is said "not supported", its link held until it
  fails.
- **Reconnection**: the reader runs on its own thread (`board-reader`). At the boot it waits 2 s
  for a known board (one plugged in at the boot is enumerated about half a second after the
  host starts), then reports it lost. Whenever the link fails (unplugged: the driver's
  disconnection event; or a transfer error, after which the drivers stop reading) the device is
  closed at once, the loss reported, and the devices attached are looked at every second
  (`femtochess_eboard_reader`'s `RETRY`) until a known board is back. So a board plugged after the
  boot, unplugged and plugged again, or dropping by itself (the e-board did, 3 s after being
  plugged in, on Linux; possibly a Linux service probing the new serial port, which nothing does
  here) all take the same path; the application reads the board's pieces anew each time.
- **Power**: when a board is opened, the log gives the current its configuration declares and
  the M5PM1's 5 V input and 5 V port voltages with it plugged (step 8 has them before); the
  host library reports no over-current to its users (its root port's over-current shows as a
  disconnection), so a board the port cannot power shows as one that drops and comes back, or
  never enumerates (measure with a USB tester).
- **The eFuse `USB_PHY_SEL`**: 1 as M5Stack ships the board (see [eFuses: never
  written](updates.md#efuses-never-written)). The USB-A port, on the
  high-speed controller's own PHY, does not depend on it.

## The sound

`src/audio.rs` and `components/femtochess_audio/shim.c`.

For the optional playback check, build with `--features test-sound` and set
`FEMTOCHESS_TEST_VOICE=en-christina` at build time. Install that voice on the card.
The tone is followed by two readings of the voice sample used in Settings. The serial
log gives the sample count and elapsed time for each decode, including card reads.
Listen for gaps. Draining the queue alone cannot establish what the speaker emitted.

Keep the factory codec driver for this wiring. The 2.0.0 fix for low-rate ES8311
streams without MCLK does not apply at 24 kHz with MCLK. A port would need to
replace the DAC mode and PA fields, set the clock multiple at stream open and map
the ES7210 microphone labels and channel mask. Check both channel orders in duplex
mode before adopting a driver that changes the sample layout.

- **The codec**, as the factory firmware sets it up: I2S port 0, master, a transmit channel of 6
  DMA buffers of 256 frames (12 KB of internal RAM), standard (Philips) format, 32-bit stereo
  slots, MCLK 256 × the rate; MCLK on GPIO 2, BCLK 6, WS 4, the codec's data on 3 (the factory
  firmware's "data in" pin: its audio tools cross the data pins, `i2s_cross_data_pins`, "because
  of the board's wiring"); the ES8311 at 0x18 on the shared I2C bus (`esp_codec_dev` adds its own
  device to it, at 100 kHz, each transaction given up after 100 ms), a slave clocked by MCLK, its
  DAC alone, no PA pin, at volume 80 (`esp_codec_dev`'s curve: −10 dB), opened at the rate: the
  I2S clock set to it, the ES8311's dividers set for MCLK = 256 × the rate, its DAC started and
  unmuted. Differences: 24 kHz where the factory firmware runs at 16 kHz; no receive channel (the
  factory firmware's is for the ES7210's microphones); the DMA's buffers cleared once sent
  (`auto_clear_after_cb`), so that the codec gets silence, not the last buffers again, when
  nothing is written; the codec's identity (registers 0xFD to 0xFF) read before its driver writes
  it, and a few registers read back for the log.
- **The rate**: 24 kHz. The voices are Opus at 24 kbit/s, super-wideband (12 kHz of audio:
  their packets are hybrid and CELT of that bandwidth), and `femtochess-audio` decodes them
  straight at the speaker's rate when Opus gives it (8, 12, 16, 24 or 48 kHz): at 24 kHz nothing
  is resampled and nothing of the voices is lost, with half the samples of 48 kHz. The cues are
  rendered at it. The ES8311's driver has the coefficients of 6.144 MHz at 24 kHz.
- **The loudspeaker** (`Speaker`, the platform's `AudioOut`): the application gives the `sound`
  thread what it plays, once (an `AudioSource`: `femtochess_audio::mixer`, as in the
  simulator, where cpal's callback takes from it). The thread takes 16-bit mono samples from it
  256 at a time and writes them to the codec, each sample on both channels in the top half of a
  32-bit slot (the ES8311 plays the left one), waiting while the DMA's buffers are full (64 ms of
  sound queued at most): the DMA sets the pace. The mixer plays what is handed to it in turn, but
  a cue handed over while a sentence is being said sounds over it at once, so within 64 ms. The
  application's cues are rendered once; its sentences are handed to the `voice` thread as the
  names of their clips (below), and a sentence that waits for its next clip goes out as silence.
  The thread is started when the application opens the loudspeaker (when its sounds are on at
  the start).
- **The amplifier** (AW8737A, its enable on the expander's IO3): off from step 7; switched on by
  the thread before a sound, never earlier than 500 ms after the codec's start (the factory
  firmware's delay after its DAC's set-up, against the noise of a DAC still settling) and 50 ms
  before the sound's first sample (the AW8737A's start-up time, 40 ms by its datasheet); switched
  off after 2 s without sound, the DAC sending silence all along, so that it neither hisses while
  idle nor pops (the factory firmware leaves it on once started). A sound after a silence
  therefore starts 50 ms late. The AW8737A's enable also selects its mode by the number of pulses
  it sees in a short time; it is only ever held high or low for seconds here (mode 1, as the
  factory firmware's).
- **The microphones** (the ES7210 at 0x40, #104) serve the voice commands, opened while they listen
  (`src/audio.rs`, `OnDemand`), and "Lend your voice" (`src/recorder.rs`, `crates/voice-recorder`),
  which runs in the application's place once the settings asked for it and the board restarted. For
  it, and when the card has a language's network (`voice-commands/`), the I2S port is a full-duplex pair (`i2s_new_channel(&cfg, &tx, &rx)`,
  as the factory firmware), the receive channel in the same standard mode with its data on GPIO 5,
  and `esp_codec_dev`'s ES7210 driver takes MIC1 and MIC2, one in each 32-bit slot, at 30 dB (the
  factory firmware takes the four inputs as TDM, at 27 to 33 dB; by its notes MIC3 is what the
  loudspeaker plays). The two directions share BCLK and WS, so one rate for both, 24 kHz. They take
  16 KB of internal RAM: 12 for the receive DMA, 4 for their thread. Measured on 2026-12-24, a man's
  voice at 40 cm: -26 dBFS over a room, the board included, at -68 (MIC1) and -70 dBFS (MIC2), no
  tone in the silence. The two microphones hear the same; the recorder keeps MIC2.
- **Memory**: the DMA's 12 KB and the `sound` thread's 8 KB stack in internal RAM; the `voice`
  thread's 64 KB stack in PSRAM; the sounds queued in PSRAM (a sentence of the voices, about 2 s, is
  96 KB, decoded a clip at a time). The `sound` thread takes no lock and frees nothing while it
  fills its buffers: the queues between the threads are wait-free (`rtrb`), and a sound played goes
  back to the application's thread, which frees it as it hands over the next one. So the last
  sentence stays in memory until then. A voice is never in memory whole: its index and its pages'
  positions (a few KB), its clips read from the card as they are said.
- **Decoding the voices** (`femtochess-audio`, on the `voice` thread, #166: the application
  hands the clips' names over and goes on), measured on the PC with `opus-pure` 0.2.6 and the
  English man's voice, "Knight takes e5, check" (4 clips, 2.1 s of sound, each clip decoded from
  its Ogg page with 80 ms of pre-roll):
  42 M x86-64 instructions at 24 kHz with `opus-pure`'s x86 paths cut out and LLVM's vectorisers
  off (the code a RISC-V build compiles), 36 M with them (AVX2); 52 M at 48 kHz (24 % more).
  That is 20 M instructions a second of sound. On the P4 (RV32IMAFC, in order, 400 MHz), counting
  1.2 to 1.5 RISC-V instructions per x86 one and 0.7 to 0.9 instructions a cycle: about 0.14 to
  0.23 s a sentence (65 to 110 ms a second of sound), around #49's estimate of 100 to 200 ms; to
  be timed on the board. The application's loop no longer waits for it; the sentence starts once
  its first clip is decoded (some 50 ms) and plays while the next ones are, on the second core
  (the `voice` thread holds an engine up that long). Not counted under `qemu-riscv32`: the RISC-V
  bench is `no_std`, and `opus-pure` needs std (its tables behind `LazyLock`, `std::io`, std's
  `f32` maths).
