// tools/installer/roms.js, which the server gives beside these scripts.

/** A chip of the catalogue, roms.json. */
export interface Rom {
  set: string;
  name: string;
  sha256: string;
  crc32: string;
  size: number;
}
export interface Entry {
  path: string;
  bytes: Uint8Array;
}
export interface Limits {
  maxBytes: number;
  maxFiles: number;
}

export function scanFiles(
  files: Blob[],
  roms: Rom[],
  onProgress?: (done: number, total: number) => void,
  digest?: (bytes: Uint8Array) => Promise<string>,
): Promise<{ rom: Rom; bytes: Uint8Array<ArrayBuffer> }[]>;
export function zip(entries: Entry[]): Uint8Array<ArrayBuffer>;
export function readStoredZip(
  source: Blob | Uint8Array,
  limits: Limits,
): Promise<Map<string, Uint8Array<ArrayBuffer>>>;
