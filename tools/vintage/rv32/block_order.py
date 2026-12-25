"""Generate an ordered list of guest offsets from a private RV32 search profile."""

import argparse
from bisect import bisect_right
from collections import Counter
from collections.abc import Iterator, Mapping
from pathlib import Path

# How often one block goes to another, by guest offsets.
Edges = Counter[tuple[int, int]]


def rows(path: Path) -> Iterator[list[str]]:
    with path.open() as source:
        for line in source:
            yield line.split()


def chains(heat: Mapping[int, int], size: Mapping[int, int], edges: Edges) -> list[list[int]]:
    """Join hot tail-to-head transfers without breaking an existing chain."""
    used = {pc for pc in heat if heat[pc] >= 1000 * size[pc]}
    groups = {pc: [pc] for pc in used}
    owner = {pc: pc for pc in used}
    for (a, b), count in edges.most_common():
        if count < 1000:
            break
        if a not in used or b not in used:
            continue
        i, j = owner[a], owner[b]
        if i == j or groups[i][-1] != a or groups[j][0] != b:
            continue
        for pc in groups[j]:
            owner[pc] = i
        groups[i].extend(groups.pop(j))

    def density(group: list[int]) -> float:
        return sum(heat[pc] for pc in group) / sum(size[pc] for pc in group)

    return sorted(groups.values(), key=density, reverse=True)


def profile(labels: Path, blocks: Path, transfers: Path) -> tuple[list[list[int]], Edges]:
    # The first pass emits increasing guest PCs, followed by another
    # increasing run for extension words and other standalone entries.
    tags = {int(addr, 16): int(pc, 16) for pc, addr in rows(labels)}
    entries = sorted(tags)
    if sorted(tags.values()) != list(range(0, 16384, 2)):
        raise ValueError("expected the 8192 unique labels of a 16 KiB region")
    split = [b for a, b in zip(entries, entries[1:]) if tags[a] > tags[b]]
    if len(split) != 1:
        raise ValueError("expected a linear first pass and one standalone pass")
    heat, size, edges = Counter(), Counter(), Counter()
    owner = {}
    for address, length, instructions, visits in rows(blocks):
        addr = int(address, 16)
        if entries[0] <= addr < split[0]:
            pc = tags[entries[bisect_right(entries, addr) - 1]]
            owner[addr] = pc
            heat[pc] += int(instructions) * int(visits)
            size[pc] += int(length)
    for source, target, visits in rows(transfers):
        a, b = owner.get(int(source, 16)), owner.get(int(target, 16))
        if a is not None and b is not None and a != b:
            edges[a, b] += int(visits)
    return chains(heat, size, edges), edges


def confidence(groups: list[list[int]], edges: Edges) -> Iterator[int]:
    """Minimum of forward and backward edge shares, rounded down in percent."""
    incoming, outgoing = Counter(), Counter()
    for (a, b), count in edges.items():
        incoming[b] += count
        outgoing[a] += count
    for group in groups:
        for a, b in zip(group, group[1:]):
            yield 100 * edges[a, b] // max(outgoing[a], incoming[b])
        yield 0


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("labels", type=Path, help="hex guest PC offset and hex native address")
    parser.add_argument("blocks", type=Path, help="hex native address, bytes, instructions, visits")
    parser.add_argument("edges", type=Path, help="hex source and target addresses, transfer count")
    args = parser.parse_args()
    groups, edges = profile(args.labels, args.blocks, args.edges)
    if not groups:
        parser.error("no hot blocks matched the supplied labels")
    print("//! Preferred 68040 block order from V11 1.Na3. Relative guest offsets only.")
    print("//! See tools/vintage/rv32/corep4x/v11-icache.md.")
    print("pub(super) const ORDER: &[u16] = &[")
    for group in groups:
        print("    " + ", ".join(f"0x{pc:04x}" for pc in group) + ",")
    print("];")
    print()
    print("// Minimum share of observed outgoing and incoming transfers to the next label.")
    print("pub(super) const SHARE: &[u8] = &[")
    print("    " + ", ".join(map(str, confidence(groups, edges))) + ",")
    print("];")


if __name__ == "__main__":
    main()
