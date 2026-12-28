// The Tasc 3.1 floppy stores the ARM monitor in CARDIO.DRV and the program
// in IMAGE.BIN. Only this verified pressing has the extents below.
export const diskSize = 1440 * 1024;
export const diskCrc = 0xb54e27ba;
const diskHash = "6fcfefc53d50229b76c7ed34f999e7072191389075537c39a02ed0573db49293";

// MDS1 interleaves little-endian 16-bit control words with literal bytes.
// The first bit of each word is the least significant one.
class Stream {
  constructor(bytes) {
    this.bytes = bytes;
    this.at = 7;
    this.bits = 1;
  }

  byte() {
    if (this.at >= this.bytes.length) throw Error("Truncated MDS1 group");
    return this.bytes[this.at++];
  }

  bit() {
    if (this.bits === 1) this.bits = 65536 | this.byte() | (this.byte() << 8);
    const bit = this.bits & 1;
    this.bits >>>= 1;
    return bit;
  }
}

// The two adaptive Huffman trees start with just the escape symbol.
// A new symbol rebuilds the tree from its sorted leaves. For an existing
// symbol only the path to the root needs to change.
class Tree {
  nodes = [{ weight: 0, symbol: "escape" }];
  parents = [];

  add(symbol) {
    const leaves = this.nodes.filter((node) => !node.children);
    if (leaves.length > 512) throw Error("Too many MDS1 symbols");
    const nodes = [{ weight: 1, symbol }];
    const parents = [];
    let next = 0;
    let left = 0;
    while (true) {
      while (parents[left] !== undefined) left++;
      let right = left + 1;
      while (parents[right] !== undefined) right++;
      if (right === nodes.length) {
        if (next === leaves.length) break;
        nodes.push(leaves[next++]);
      }
      const weight = nodes[left].weight + nodes[right].weight;
      // Leaves precede internal nodes of equal weight.
      while (next < leaves.length && leaves[next].weight <= weight) nodes.push(leaves[next++]);
      parents[left] = nodes.length;
      parents[right] = nodes.length;
      nodes.push({ weight, children: [left, right] });
      left = right;
    }
    this.nodes = nodes;
    this.parents = parents;
  }

  read(stream) {
    const { nodes, parents } = this;
    let i = nodes.length - 1;
    while (nodes[i].children) i = nodes[i].children[stream.bit()];
    const symbol = nodes[i].symbol;
    while (i !== undefined) {
      const weight = ++nodes[i].weight;
      let j = i;
      while (j + 1 < nodes.length && nodes[j + 1].weight < weight) j++;
      if (j !== i) {
        [nodes[i], nodes[j]] = [nodes[j], nodes[i]];
        for (const k of [i, j]) {
          for (const child of nodes[k].children ?? []) parents[child] = k;
        }
      }
      i = parents[j];
    }
    if (symbol !== "escape") return symbol;
    let value = 0;
    for (let bit = 0; bit < 9; bit++) value = value * 2 + stream.bit();
    this.add(value);
    return value;
  }
}

/** Unpack a Tasc MDS1 group of known length. */
export function unpackGroup(bytes, size) {
  if (
    bytes.length < 7 ||
    bytes[0] !== 77 || bytes[1] !== 68 || bytes[2] !== 83 || bytes[3] !== 49 ||
    size !== (bytes[4] | (bytes[5] << 8) | (bytes[6] << 16)) ||
    size > 96 * 1024
  ) throw Error("Invalid MDS1 header");
  const stream = new Stream(bytes);
  const lengths = new Tree();
  const distances = new Tree();
  const data = new Uint8Array(size);
  let at = 0;
  let fill = 0;
  while (at < size) {
    const token = lengths.read(stream);
    if (token & 256) {
      data[at++] = token & 255;
      continue;
    }
    const count = token & 127;
    if (count > size - at) throw Error("MDS1 run exceeds group");
    let back = stream.byte();
    if (token & 128) back |= distances.read(stream) << 8;
    else if (back < 2) {
      if (back === 0) fill = stream.byte();
      data.fill(fill, at, at + count);
      at += count;
      continue;
    }
    if (!back || back > at) throw Error("Invalid MDS1 distance");
    for (let i = 0; i < count; i++, at++) data[at] = data[at - back];
  }
  if (stream.at !== bytes.length) throw Error("Trailing MDS1 data");
  return data;
}

export async function chessMachineImages(disk, digest) {
  if (disk.length !== diskSize || (await digest(disk)) !== diskHash) return [];
  const chess = unpackGroup(disk.subarray(45056, 45056 + 58069), 90702);
  const risc = unpackGroup(disk.subarray(152064, 152064 + 29330), 61394);
  const monitor = 0x8000 + 0xf63;
  // Return independent copies so that no PC files accompany the two images.
  return [chess.slice(monitor, monitor + 0xb50), risc.slice(38)];
}
