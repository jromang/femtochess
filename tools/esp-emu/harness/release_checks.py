"""The release's summary."""

import hashlib
import json
import os
import pathlib
import re
import subprocess
from typing import Any

from harness.measures import heap_marks
from harness.release_run import GAIA_SHA256, RELEASE_FROM, RELEASE_ITEMS, ReleaseRun
from harness.update_checks import sha_checks
from harness.update_run import BELOW_FACTORY, FACTORY


def release_summary(
    out: pathlib.Path,
    run: ReleaseRun,
    folder: pathlib.Path,
    manifest: dict[str, Any],
    verified: str,
) -> None:
    log = (out / "p4.log").read_text(errors="replace")
    image = run.image
    lines = []

    def found(pattern: str, after: int = 0) -> str | None:
        m = re.compile(pattern).search(log, after)
        return m.group(0)[:220] if m else None

    def all_of(pattern: str) -> list[str]:
        return [m.group(0)[:220] for m in re.finditer(pattern, log)]

    new_start = log.find(f"FemtoChess {run.version} on the CoreP4X")
    before, after = (log[:new_start], log[new_start:]) if new_start >= 0 else (log, "")
    starts = all_of(r"FemtoChess \S+ on the CoreP4X")
    hops = sorted(set(re.sub(r"^.*https: ", "", h) for h in all_of(r"https: \d+ from [^\n]*")))
    marks = [int(n) for n in re.findall(r"stack of update: (\d+) bytes never used", before)]
    checks = [
        (
            "the release",
            f"{manifest['release']}, firmware {manifest['firmware']['version']} "
            f"({manifest['firmware']['size']} bytes) at {manifest['firmware']['url']}",
        ),
        (
            "signed by the release key (release-tool verify)",
            verified.split(": ", 1)[-1] if "by the release key" in verified else None,
        ),
        ("starts, in order", " → ".join(s.split()[1] for s in starts) or None),
        ("v1 checks the release's signature", found(r"updates: a release signed by the \S+ key")),
        ("v1 finds it", found(r"updates: \S+ available[^\n]*")),
        (
            "the firmware from the test server (the emu build's mirror)",
            found(r"emu: the releases' \S+ from the test server[^\n]*"),
        ),
        ("Hugging Face's redirects followed (Https)", "; ".join(hops) or None),
        ("v1 downloads it", found(r"updates: downloaded and in place \(firmware: true\)")),
        (
            "v1 asks for the install",
            found(r"update: update/femtochess\.bin installs at the next start"),
        ),
        ("the install mode: the manifest", found(r"install: the manifest signed by[^\n]*")),
        (
            "the install mode: the image",
            found(r"install: \S+: an ESP32-P4 application image[^\n]*"),
        ),
        ("the install mode: ready", found(r"install: \S+ ready to write[^\n]*")),
        ("the flasher", "; ".join(m[:160] for m in all_of(r"flasher: pass \d+: [^\n]*")) or None),
        ("the flasher's end", found(r"flasher: (?:installed|NOT installed)[^\n]*")),
        (f"{run.version} starts", found(rf"FemtoChess {re.escape(run.version)} on the CoreP4X")),
        (
            f"{run.version} says it was updated",
            found(rf"updates: updated from {RELEASE_FROM} to {re.escape(run.version)}"),
        ),
        (
            f"{run.version} confirms",
            found(rf"updates: firmware {re.escape(run.version)} confirmed"),
        ),
        (
            f"{run.version} is the plain build: no emu line after its start",
            "none" if new_start >= 0 and "emu:" not in after else None,
        ),
        (
            f"{run.version}: the e-board's USB host (step 16)",
            found(r"bring-up 16/19 [^\n]*", max(new_start, 0)),
        ),
        (
            "the update thread's stack over HTTPS (32 KB, src/tasks.rs)",
            f"at most {32 * 1024 - min(marks)} bytes used ({min(marks)} never used)"
            if marks
            else None,
        ),
    ]
    checks += sha_checks(before)
    for what, path in run.reads:
        if path.exists():
            data = path.read_bytes()
            merged = (out / "p4.bin").read_bytes()
            same = all(data[o : o + n] == merged[o : o + n] for _, o, n in BELOW_FACTORY[:2])
            checks.append(
                (
                    f"flash below 0x{FACTORY:X}, {what}",
                    "bootloader and table as flashed" if same else "CHANGED",
                )
            )
    factory = out / "factory-install.bin"
    if factory.exists():
        checks.append(
            (
                "the factory partition after the install",
                "the release's image exactly"
                if factory.read_bytes() == image.read_bytes()
                else "NOT the release's image",
            )
        )
    files = {f["path"]: f for item in manifest["items"] for f in item["files"]}
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    wanted = [path for paths in RELEASE_ITEMS.values() for path in paths] + [
        "voices/fr-christina.opus"
    ]
    for path in wanted + ["femtochess/pack.json"]:
        target = out / "card-files" / path
        target.parent.mkdir(parents=True, exist_ok=True)
        copied = subprocess.run(
            ["mcopy", "-o", "-i", str(out / "card.img"), f"::/{path}", str(target)],
            capture_output=True,
            env=env,
            check=False,
        )
        if copied.returncode != 0:
            checks.append((f"the card's {path}", None))
            continue
        data = target.read_bytes()
        if path == "femtochess/pack.json":
            record = json.loads(data)
            release = record.get("release") or (record.get("manifest") or {}).get("release")
            checks.append(
                (
                    "the card's record",
                    f"release {release}, installed {', '.join(record.get('installed', []))}",
                )
            )
            continue
        digest = hashlib.sha256(data).hexdigest()
        good = digest == files[path]["sha256"] and (
            path != RELEASE_ITEMS["gaia"][0] or digest == GAIA_SHA256
        )
        checks.append(
            (
                f"the card's {path}",
                f"{len(data)} bytes, SHA-256 {digest[:16]}…, "
                f"{'the release' if good else 'NOT the release'}'s"
                if good
                else None,
            )
        )
    checks += heap_marks(log)
    for what, result in checks:
        lines.append(f"{'ok ' if result else 'NO '} {what}: {result or '-'}")
    lines.append("")
    lines.append("events: " + "; ".join(run.events))
    text = "\n".join(lines)
    (out / "summary.txt").write_text(text + "\n")
    print(text)
