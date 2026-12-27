# Updates and security

## eFuses: never written

**FemtoChess never writes an eFuse.** eFuses are one-time bits in the chip: a write cannot be
undone. So FemtoChess uses no Secure Boot, no flash encryption, no NVS encryption and no HMAC
key, and none of its code or components programs an eFuse. It only reads some for its log (for
example `USB_PHY_SEL`, step 16).

`build.rs` enforces this. The build fails if a source file under `src/` or `components/` calls
one of ESP-IDF's eFuse-writing functions, or if `sdkconfig.defaults` turns on Secure Boot, flash
encryption or NVS encryption.

**`USB_PHY_SEL` is M5Stack's own setting, and FemtoChess expects it set.** M5Stack's
documentation says the CoreP4X ships with `USB_PHY_SEL = 1`
([CoreP4X](https://docs.m5stack.com/en/core/CoreP4X)), once and for all. With it set:

| GPIO | USB-C socket | Use |
|---|---|---|
| 26/27 | debug | USB-Serial-JTAG: the console, and flashing over USB |
| 24/25 | host | the full-speed host |

The factory firmware checks the bit at start. If a board still has 0, it shows a dialog "USB PHY
eFuse configuration" and programs the bit after a 3 s countdown or on "Yes"; with the bit already
1 it shows nothing. **Accepting it, or letting the countdown end, is fine:** it puts the board in
the configuration M5Stack documents. A board left at 0 would have its console and USB flashing on
the host socket's pins instead of the debug socket.

FemtoChess itself still never writes it. It logs the bit at step 16, and its documentation
assumes 1.

## The NVS

The game in progress is kept in the NVS (namespace `femtochess`, `platform::Store`), each write
whole or not at all. The secrets (the Lichess token, the Wi-Fi passwords, the computers' tokens)
are in a namespace of their own, `secrets`, **unencrypted, by decision of 2026-12-15**: NVS
encryption needs flash encryption or an HMAC key in eFuses, which this firmware never turns on.
They never go to the SD card or to the logs, nor to the C6 module's flash: its Wi-Fi driver runs
without its NVS (`src/wifi.rs`), so a network's password lives in the module's RAM only, until the
next network or the module's reset. The `nvs_keys` partition stays, unused. Keys longer than the
NVS's 15 characters are hashed (`src/nvs.rs`).

## Updates: the install mode, the flasher and the rescue (#58)

The board has one application partition, `factory` (`partitions.csv`): no second slot to write
while the firmware runs. A new firmware is downloaded to the card by the application
(`crates/update`, Settings › Updates), then written over the running one at the next start, from
PSRAM, by a flasher in internal RAM. **A power cut during that write (about a minute on the board)
leaves the board without a firmware: it is then reflashed over USB with the web installer.** The
developer chose this over changing the partitions (decided on 2026-12-18).

**The install.** Restart to install writes `fw-install = update VERSION SHA-256` in the NVS
(namespace `femtochess`, `src/update.rs`), the image that the player said yes to, and the application restarts the board. Early in the next start,
after the bring-up and the card but before the radio, the engines and the application, the
install mode (`src/install.rs`):
1. copies the running image to the card, `update/previous.bin`, with its version, size and
   SHA-256 in `update/previous.json`, unless that copy is already there (its length from the
   image's header and segments, its SHA-256 read from the flash); and keeps that version and that
   SHA-256 in the NVS (`fw-previous`), for the rescue;
2. reads `update/femtochess.bin` into the PSRAM, whole (14.2 MB, contiguous), hashing it (on the
   SHA accelerator, as every SHA-256 of the install mode: below, #203);
3. checks it against `update/latest.json` and its signature, checked again (the release key; the
   test key too only in the `emu` build): the firmware for the `corep4x`, its size and SHA-256, the
   very image asked for, newer than the one that runs. Another release put on the card meanwhile is
   refused, an older one above all, whose signature is as good (`femtochess_board_logic::install`);
4. checks that it is an ESP32-P4 application image: its magic byte, chip id 0x0012, its segments
   up to its checksum, the SHA-256 the build appends (the bootloader's own check), its
   application description; and that this chip's bootloader would start it, with ESP-IDF's own
   checks (`bootloader_common_check_chip_validity`, `bootloader_common_check_efuse_blk_validity`:
   the chip revisions and eFuse block revisions the image accepts). **A release's image must be
   saved with our bootloader** (`espflash save-image --bootloader …/bootloader.bin`): without it,
   espflash writes its own bootloader's range into the header, up to chip revision v1.99, and the
   bootloader of this v3.1 chip refuses it ("chip revision check failed", seen under esp-emu);
   the install mode now refuses such an image before writing anything;
5. shows "Installing FemtoChess X", "Do not switch the board off. It restarts by itself in about a
   minute." with an empty progress bar, in the language of the card's preferences (the updates'
   page drawn by Slint: `femtochess_ui_model::installing_view`, six languages);
6. forgets the install asked for (a start that fails from here on does not try it again) and calls
   the flasher.

Anything wrong before the flasher's point of no return writes nothing: the install is forgotten,
why is kept in the NVS (`fw-note`), and the board restarts as it was; the application then says
"The new firmware could not be installed." on Home and on the updates' page
(`platform::Update::failed_install`). A start that follows a crash while an install was asked
forgets it too (the install mode itself may have crashed).

**The flasher** (`components/femtochess_flasher/`, C, FemtoChess's own code; its header gives the
reasons in full, with ESP-IDF's sources):
- **ESP-IDF's flash driver, not the ROM's legacy functions.** `esp_rom_spiflash_*` read their
  chip's description through `rom_spiflash_legacy_data` (0x4ffbffe8), in the memory ESP-IDF gives
  the heap once the scheduler runs (`heap/port/esp32p4/memory_layout.c`), and the ROM's header says
  not to call them from an application. `esp_flash_*` on the default chip, the NVS's own driver,
  is in IRAM (`SPI_FLASH_PLACE_FUNCTIONS_IN_IRAM`); its OS hooks are the flasher's, as the panic
  handler gets its no-OS ones.
- **The caches and the PSRAM.** The P4's flash and PSRAM have their own MSPI controllers
  (`SOC_PSRAM_MEMSPI_IS_INDEPENDENT`) behind one cache; ESP-IDF keeps that cache on during a write
  when no flash page is mapped (`spi_flash_os_func_app.c`, the firmware run from PSRAM). This
  firmware runs from the flash, so the flasher does what ESP-IDF does for it: each 64 KB block is
  copied from the PSRAM into an internal buffer with the cache on and the flash idle, then erased
  and written with the external memory's cache suspended (`esp_cache_suspend_ext_mem_cache`, its
  `start` hook).
- **Nothing else runs**: all interrupts off on its core, the other core stalled
  (`esp_cpu_stall`), the branch predictor off; its code in IRAM and its data in DRAM
  (`linker.lf`), built without jump tables nor hidden `memcpy`, its stack the application's task's
  (internal RAM, checked). Every function it reaches by direct calls is in IRAM or ROM (checked in
  the ELF); the only exception in ESP-IDF's driver is an error log for an I/O mode the chip lacks,
  which the boot's own reads would have met. Its calls through pointers too: the SPI1 host's
  driver has two functions in the flash (`supports_direct_read`/`_write`, `spi_flash_hal.c`), which
  `esp_flash_read`/`_write` call with the cache on, so once their block is rewritten the new
  image's bytes run there (under esp-emu: an illegal instruction after 211 of 218 blocks, when the
  two images' layouts differed). The flasher writes through a copy of that driver in internal RAM
  with those two replaced, and checks, before the point of no return, that every function of that
  copy and of the chip's driver is in IRAM or ROM.
- **The watchdogs**: the task and interrupt watchdogs (MWDT0, MWDT1) disabled, as
  `esp_restart_noos` does, and the RTC watchdog kept off, as the application keeps it. It is no
  safety net here: a reset in the middle of the write leaves the same half-written partition as a
  hang. (An earlier esp-emu run with it armed and fed reset the chip after 208 of 218 blocks; that
  was the crash above, in the host driver's functions left in the flash, which the panic handler
  ends with an RTC watchdog of its own, `esp_panic_handler_enable_rtc_wdt`, not the feed failing.)
  The flash driver's own timeouts end a wait the flash never ends.
- **The screen**: ESP-IDF's DPI driver restarts the panel's DMA from its interrupt at each frame's
  end, so with the interrupts off the flasher restarts it itself, as that interrupt would, on the
  frame buffer shown (a link list item of its own). It has 5 ms after each frame to do so, or the
  panel turns blue: it looks at the DMA in the driver's wait for a command (`poll_cmd_done`,
  replaced), in the console's and between two parts of the hash (#259). The
  progress bar is copied into that frame from the same screen drawn with the bar full, then
  written back from the cache.
- **The end**: the partition read back and hashed (SHA-256 in software, in IRAM); the same as the
  image's: the chip reset (`esp_rom_software_reset_system`); else the image written once more,
  checked, and the chip reset all the same.
- **Only the factory partition**: the blocks the image covers, within the partition the table
  names `factory` (checked before the point of no return). Never the bootloader, the table, the
  NVS, and never an eFuse (`build.rs`'s guard covers the component).

**The rescue.** Every start that follows a crash (a panic, a watchdog, a locked CPU) counts as a
failed one (`fw-bad-starts` in the NVS); any other start (a power-on, the board's own restart)
begins the count again, and so does a start that runs for 30 s (`App` calls
`platform::Update::confirm` once a start after `CONFIRM_AFTER`; a new firmware's version is kept
then too). After two failed starts in a row the third leaves the card's content out
([After a crash](crashes.md)): a crash that the card causes stops there, the firmware kept. If that
start fails too, and `update/previous.bin` is there, of another version than the one that runs, and is
the image that `fw-previous` names in the NVS, the install mode puts it back the same way: the one
install that goes back to an older version. The application then says that the new firmware could not
be installed. The record beside the image on the card counts only while the NVS has none, after an
install by 0.2.9 or older: the first start that runs for 30 s copies it there. A previous image that
does not check is removed, so that it is not tried again.
- **It covers** a firmware that crashes after the early start: once the card is mounted (bring-up
  step 11) and within its first 30 s, as a firmware that fails at every start does.
- **It does not cover** a crash before the install mode (the bring-up's steps 1 to 11, the PIE's
  kernels), a firmware that crashes or hangs only after running 30 s, a bootloader that cannot load the image, nor a power cut while the flasher
  writes: then only a reflash over USB (the web installer) brings the board back.

## Releases: how a board finds them, how one is made (#58)

**Where a board looks.** Since 0.2.1 the board reads `latest.json` and `latest.json.sig` from
`https://jromang.github.io/femtochess/updates` once a day when online and outside a game,
or on **Check now**. It verifies the signature against `crates/sdpack/keys/release.pub`.
The manifest pins the versioned GitHub Releases application and each SD file by size and SHA-256.
Earlier builds need a one-time USB install.

**Hugging Face's redirects** (`src/https.rs`). Hugging Face answers every `resolve/` URL with a
redirect: its large files (stored by Xet, the firmware's image, Maia's weights, the voices'
packs…) to its CDN, by a signed URL (302, `us.aws.cdn.hf.co` from here); its small files (the
manifest, the voices' indexes, `books.ini`) to a path on its own server (307,
`/api/resolve-cache/…`). ESP-IDF v6.1's client refuses the second: from an HTTPS server it follows
`https://…` targets only (`esp_http_client_set_redirection`), so the board's `Https` follows the
redirects itself: a GET only, up to 5, never from HTTPS down to HTTP, each hop on a connection of
its own, the last one closed first, the `Authorization` header dropped (as ureq does on the PC).
Measured on 2026-12-18 with `curl --http1.1`, Hugging Face's redirects carry 2.7 to 2.9 KB of
headers, their longest line the `Location` (1,049 to 1,162 bytes), and the request line to the
CDN is 1,029 to 1,142 bytes. That line must fit the client's send buffer (`buffer_size_tx`,
written whole, else "Out of buffer"): it is 4 KB now, 2 KB before. The receive buffer
(`buffer_size`, 4 KB) bounds no header: ESP-IDF's parser appends each value across reads, up to
80 KB in all (`HTTP_MAX_HEADER_SIZE`). Both buffers are allocated with each connection, in PSRAM.

**Making a release**

1. Update both Cargo package versions and the three lockfiles (`fuzz/Cargo.lock` too), give `CHANGELOG.md`'s unreleased changes a
   section of the version and its date (the release's notes are taken from it and from
   `tools/release/notes.md`), and merge to `main`. Use a new version for every release.
2. To test before publishing, run `tools/release.sh --key PATH` on a clean checkout. Test the
   signed folder with `tools/esp-emu/run.py --scenario release --release target/release-X.Y.Z`.
3. Publish a stable GitHub Release tagged `vX.Y.Z` at that commit, **with no firmware attached**: the
   workflow builds what it signs from the tag (an hour at most). It stops at a firmware that it did not
   build itself: remove the release's `.bin` files, `manifest.json`, `SHA256SUMS` and `latest.json*`,
   then run it again.
4. The [workflow](https://github.com/jromang/femtochess/blob/main/.github/workflows/installer.yml) checks the tag, USB manifest and image,
   extracts the application at 0x20000, refuses a build made for tests (below), and builds the
   update manifest. The signing job uses
   the `release` environment’s `OTA_SIGNING_KEY` secret (the complete release key file)
   and verifies the signature with the embedded public key. The publishing job attests who built the
   images and from which commit (`gh attestation verify`), and uploads the assets
   before deploying the installer and metadata to Pages. Existing assets must match exactly.
5. Check what is published with `tools/release.sh --check-published X.Y.Z`: the signature, the image
   that the manifest names, its attestation. To retry the workflow, select the latest stable release
   tag: an image that it built from that tag is taken again.

**Forum announcements.** Preview the changelog entry and downloads locally with
`python3 tools/release/announce.py vX.Y.Z`. After a stable release deploys to Pages, the workflow
saves the same Markdown as the `forum-announcement` artefact. Manual deployments skip this job.

**Manual publication (default).** Sign in to the forum, then choose **Publish on the forum** in
the GitHub Actions run summary. This opens a draft in
[Announcements](https://femtochess.discourse.group/c/announcements/4). If the full announcement
is too long for the link, the draft keeps the downloads, installation instructions and a link
to the full release notes. It also keeps the changelog introduction when it fits. The full
announcement remains in the artefact. Check both downloads and make sure the version has no
announcement yet, then select **Create Topic**.
To generate the same link locally, add `--forum-summary` to the preview command.

**Optional automatic publication.** On a forum with API access, set the
repository's Actions variable `DISCOURSE_API_USERNAME` to the exact forum username and store the
key in the Actions secret `DISCOURSE_API_KEY`. [Create a single-user key](https://meta.discourse.org/t/create-and-configure-an-api-key/230124)
with only the granular `topics:write` permission. Leave `topic_id` blank to allow new topics.
The key can post wherever the account can, so prefer a dedicated account with limited permissions
that can start topics in Announcements.

With both settings present, the workflow skips the manual link and waits up to 15 minutes
for both desktop downloads before posting.
If publication fails, check the forum and moderation queue before rerunning the failed job.
The workflow recognises its own topics by release tag. A manually created post lacks that identifier.

**The `release` environment**, in the repository's settings on GitHub, guards the key: restrict it to
release tags, limit the creation of tags to maintainers, and give it a **required reviewer**, so that
no signature is made before someone has looked at the run.

**What is never signed.** The test key's private half is in the repository, for the tests: a firmware
that trusts it takes anyone's update. It is compiled only with `femtochess-sdpack`'s `test-key`
feature, which the `emu` and `pie-check` builds turn on, and the `emu` and `faults` builds carry a
mark besides.
`release-tool check-image` refuses an image that holds either, and `release-tool sign` asks for the
image with any other key than the test key, checks that the manifest names it, and refuses it too
(`crates/release-tool/src/release_image.rs`).

**Replacing the release key.** A manifest says with which set of keys it is signed: `"keys": 1` today,
nothing up to 0.2.9. A firmware trusts the sets it was built with (`femtochess_sdpack::KEY_SET`), and
older ones ignore the field. To replace the key:
1. release a firmware that trusts the new key, its `KEY_SET` one higher, and that looks for its next
   releases under another name (`latest-2.json`). Sign that release with the old key;
2. leave it for good as `latest.json`: a board of any age finds it, and goes on from there;
3. sign the next releases with the new key, `"keys": 2`, under the new name.

A key that leaked needs the same, at once; the boards that did not take the first step before someone
else signed a release are safe only once they are reinstalled over USB. A board that meets a set later
than its own says that the release needs the web installer.

**Where the version shows**: the boot log's first line (`FemtoChess X on the CoreP4X`,
`update::VERSION`); Settings › Updates (its row and its page); Improv's device info, which the web
installer reads; the web installer's manifest (`build-firmware.sh`: the version and the commit);
the image's own description, which ESP-IDF's boot log prints as `App version` (the commit, as `git
describe` gives it when ESP-IDF's configure step last ran: `tools/release.sh` runs it again).

**The first release on the board.** What esp-emu cannot tell ([its runs](emulator.md)) is measured on the board
with the first release, once it is published:
1. on the PC, set `boards/corep4x/Cargo.toml`'s version to `0.1.99` (not committed), build and
   flash with the web installer (`tools/installer/build-firmware.sh`), then set it back;
2. the board joins Wi-Fi; Settings › Updates finds the latest release on Check now. Check the real
   network, GitHub redirects, certificate bundle and release key.
3. Download (with Gaia's network or a voice ticked, for files from the CDN and from Hugging Face's
   cache): note the time; the console's `stack of update: N bytes never used` (32 KB in PSRAM)
   and the internal RAM's lowest mark;
4. Restart to install, on the console: the install mode's lines, then `flasher: pass 1: written
   in N ms, read back and checked in M ms: SHA-256 equal` and `installed in T ms`: **the write
   time** (38 s on 27 December 2026, and 3 s to check; esp-emu writes at once) and the panel's
   frames while it writes: some 62 a second, 2,535 in 41 s (the bar must move, without blue);
5. 0.2.0 starts, Home says "Updated to FemtoChess 0.2.0", the console `updates: firmware 0.2.0
   confirmed` after 30 s, Settings › Updates "0.2.0 · up to date";
6. the times and marks written here.

## The updates' hashes on the SHA accelerator (#203)

**What runs on it.** Ed25519's SHA-512, in every check of a release's signature (the update
service's, the install mode's), and the large SHA-256s: each download, as it comes; the install
mode's (the image read into PSRAM, the running image kept on the card, the SHA-256 an image
appends); the files of a card without a record, hashed once at its first check. `src/sha.rs`
installs them at start, before the install mode, through `femtochess_sdpack::hash`'s hook; the
PC keeps the `sha2` crate's. The ROM index and each chip loaded from a ZIP use the same
hardware SHA-256. Software SHA-256 remains for Lichess sign-in and the bridge's HMAC,
as does the flasher's own SHA-256 in IRAM,
which runs with the caches and the interrupts off.

**The accelerator** (ESP32-P4 TRM v1.0, chapter 32; `SOC_SHA_SUPPORT_SHA512` and the others in
ESP-IDF v6.1.1's `soc_caps.h`) hashes SHA-1, SHA-224, SHA-256, SHA-384, SHA-512, SHA-512/224,
SHA-512/256 and SHA-512/t, a block at a time or by DMA. The firmware reaches it through ESP-IDF's
PSA Crypto (`psa_hash_setup`, `_update`, `_finish`): with `CONFIG_MBEDTLS_HARDWARE_SHA` (on by
default) its ESP driver runs SHA-256 and SHA-512 there, and TLS already linked it. mbedTLS 4 has no
software SHA-512 in this build (the driver replaces it), and its `mbedtls_sha512` is no longer
public. The driver hashes 513 bytes or more by DMA, 3968 bytes at a time, straight from PSRAM (no
copy: neither flash encryption nor the PSRAM's ECC asks for an alignment), and keeps each hash's
state in a context of its own, in internal RAM; it takes the accelerator for each update under
ESP-IDF's lock, which it shares with the AES accelerator (TLS's records): hashes on several threads,
and TLS beside them, each wait their turn for one update (16 or 64 KB). A hash that fails refuses
the signature, or is not the file's.

**The flash.** 35,792 bytes less: 14,206,528 bytes, from 14,242,320. `sha2::sha512::compress512`
(36,074 bytes) has left the link, with `<sha2::Sha256 as Digest>::finalize`; the hook, the PSA
calls and the strict check's own tests of R and of the key (`VerifyingKey::is_weak`, in place of
`EdwardsPoint::is_small_order`) take some 3 KB.

**The `pie-check` and `emu` builds** check the accelerator at start (`src/sha.rs`, `check`):
FIPS 180-4's examples for SHA-256 and SHA-512 (the one million `a` among them, whole and in uneven
pieces across the blocks and the DMA's sizes), the test key's signature of a fixed message,
accepted, and refused once altered (`femtochess_sdpack::hash::known_answers`, which the PC's tests
check in software); then they time it against `sha2`. Built for esp-emu, `sha2`'s SHA-512 is in
for the comparison (the `emu` feature), and would be used for the run if the accelerator's gave
wrong answers there. Under esp-emu every answer is right ("The SHA accelerator", in
[In Espressif's emulator](emulator.md)). **On the
board, to confirm**: the `pie-check` build's known answers on the real accelerator (the plain build
has no SHA-512 but the accelerator's: a wrong one would refuse every release), its times against
`sha2` (esp-emu's are not the board's), and a release downloaded over HTTPS and installed.
