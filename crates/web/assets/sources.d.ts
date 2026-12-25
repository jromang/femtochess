// tools/installer/sources.js, which the server gives beside these scripts.
export function sourceKind(source: string): "https" | "ipfs" | "magnet" | null;
export function downloadSource(
  source: string,
  options: { signal: AbortSignal; onProgress: (bytes: number) => void },
): Promise<Blob>;
