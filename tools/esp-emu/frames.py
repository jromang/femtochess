#!/usr/bin/env python3
"""The CoreP4X's screen under esp-emu: the panel on the ESP32-P4's MIPI-DSI link, each frame the
firmware changes written to a PNG, headless.

  frames.py PORT OUT_DIR --emu-tools DIR [--max N]

A device on esp-emu's co-simulation socket (`esp-emu ... --cosim-tcp 127.0.0.1:PORT`), from
Espressif's own `dsi-view` (`tools/cosim_tcp/devices/dsi_view.py` of the esp-emulator repository,
Apache-2.0, whose `tools/` folder `--emu-tools` names): the panel on virtual channel 0, sent the
frame buffer's rows that changed. Where `dsi-view` rewrites one PNG, this writes one per frame
that changed, `OUT_DIR/frame-NNNN-<emulated ms>.png`, once the next frame starts or the emulator
leaves: the frame buffer as the firmware drew it (the panel's own state, its sleep or its
brightness, is not applied), so turned by 180° as the board draws for its panel mounted upside
down.
"""

import argparse
import os
import sys


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("port", type=int)
    ap.add_argument("out", help="the folder of the PNG files")
    ap.add_argument(
        "--emu-tools", required=True, help="the esp-emulator repository's tools/ folder"
    )
    ap.add_argument(
        "--max", type=int, default=400, help="the most frames written (default %(default)s)"
    )
    args = ap.parse_args()
    sys.path.insert(0, args.emu_tools)
    from cosim_tcp import Session
    from cosim_tcp.devices.dsi_view import DsiView
    from cosim_tcp.picture import png

    os.makedirs(args.out, exist_ok=True)

    class Frames(DsiView):
        """`dsi-view`, a PNG for each frame that changed."""

        def __init__(self) -> None:
            super().__init__(argparse.Namespace(vc=0, out=None, every=0.0, commands=False))
            self.shown = None  # the frame whose rows are in the buffer
            self.shown_at = 0  # the emulated time of its last row, in ns
            self.count = 0

        def dsi(self, ev: tuple) -> None:
            if ev[0] == "rows" and self.width and self.shown is not None and ev[1] != self.shown:
                self.save()
            super().dsi(ev)
            if ev[0] == "rows":
                self.shown = ev[1]
                self.shown_at = self.bus.now

        def save(self) -> None:
            if self.shown is None or self.count >= args.max:
                return
            shown = self.render()
            if shown is None:
                return
            name = os.path.join(
                args.out, f"frame-{self.count:04d}-{self.shown_at // 1_000_000:08d}ms.png"
            )
            with open(name, "wb") as f:
                f.write(png(*shown))
            self.count += 1
            print(f"{name}: frame {self.shown}", flush=True)
            self.shown = None

        def idle(self) -> None:
            pass

        def closed(self) -> None:
            self.save()
            print(f"{self.count} frames written", flush=True)

    failures = Session(args.port, [Frames()], name="frames.py").run()
    if failures:
        sys.exit("; ".join(failures))


if __name__ == "__main__":
    main()
