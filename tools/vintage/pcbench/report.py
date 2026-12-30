"""Summarise the complete reference matrix without discarding failed trials."""

import argparse
import csv
import statistics
import sys
from pathlib import Path
from typing import TextIO

from . import detect, pc, profiles

Row = dict[str, str]


def summarise(rows: list[Row]) -> dict[str, object]:
    if not rows:
        return {"trials": 0, "status": "missing"}
    trials = sorted(int(r["trial"]) for r in rows)
    if trials != list(range(1, len(rows) + 1)):
        raise ValueError("Incomplete or duplicated trial numbers")
    result: dict[str, object] = {"trials": len(rows)}
    status = {r["status"] for r in rows}
    if status != {"observed"}:
        return dict(result, status="partial" if len(status) > 1 else status.pop())
    replies = sorted({r["reply"] for r in rows})
    if not set(replies) <= set(detect.REPLIES):
        raise ValueError("Illegal first reply")
    result["reply"] = "/".join(replies)
    if len(replies) > 1:
        return dict(result, status="varied")
    result["status"] = "observed"
    response = [int(r["response_ms"]) for r in rows]
    if min(response) <= 0:
        raise ValueError("Invalid response time")
    result["response_ms"] = statistics.median(response)
    if rows[0]["game"] in detect.MARKERS:
        intervals = [int(r["indicator_to_reply_ms"]) for r in rows]
        if any(not 0 < t < end for t, end in zip(intervals, response, strict=True)):
            raise ValueError("Invalid search indicator time")
        result["indicator_to_reply_ms"] = statistics.median(intervals)
    return result


def report(source: TextIO, output: TextIO) -> None:
    groups: dict[tuple[str, str, str], list[Row]] = {
        (game, move, cpu): []
        for game in profiles.BOARDS
        for move in profiles.MOVES
        for cpu in pc.CPUS
    }
    builds: dict[str, str] = {}
    for row in csv.DictReader(source):
        game = row["game"]
        key = (game, row["move"], row["cpu"])
        if key not in groups:
            raise ValueError(f"Unknown reference case {key}")
        if row["sha256"] and builds.setdefault(game, row["sha256"]) != row["sha256"]:
            raise ValueError(f"Mixed archives for {game}")
        groups[key].append(row)
    controls = set(profiles.controls())
    fields = [
        "group",
        "game",
        "move",
        "cpu",
        "trials",
        "status",
        "reply",
        "response_ms",
        "indicator_to_reply_ms",
    ]
    writer = csv.DictWriter(output, fields, lineterminator="\n")
    writer.writeheader()
    for (game, move, cpu), rows in groups.items():
        group = "control" if game in controls else "candidate"
        writer.writerow(dict(group=group, game=game, move=move, cpu=cpu, **summarise(rows)))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trials", type=Path)
    with parser.parse_args().trials.open(newline="") as source:
        report(source, sys.stdout)


if __name__ == "__main__":
    main()
