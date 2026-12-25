const maxBytes = 2 * 1024 ** 3;
const gateways = ["https://gateway.pinata.cloud", "https://ipfs.filebase.io"];

export function sourceKind(link) {
  if (/^magnet:/i.test(link)) return "magnet";
  if (/^https?:\/\//i.test(link)) return "http";
  if (/^(ipfs:|\/ipfs\/|Qm|ba[fg])/i.test(link)) return "ipfs";
  return "";
}

function ipfsUrl(link) {
  const path = link.replace(/^(ipfs:\/\/|\/ipfs\/)/i, "");
  // Only immutable CID roots, with an optional UnixFS file path. Helia checks the CID.
  if (!/^(Qm[1-9A-HJ-NP-Za-km-z]{44}|b[a-z2-7]{20,})(\/[^?#\\]*)?$/.test(path)) {
    throw new Error("Enter an IPFS CID or ipfs://CID/archive.zip.");
  }
  return "ipfs://" + path;
}

function loadHelia(signal) {
  if (globalThis.HeliaVerifiedFetch) return globalThis.HeliaVerifiedFetch;
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = "https://cdn.jsdelivr.net/npm/@helia/verified-fetch@8.1.3/dist/index.min.js";
    script.integrity = "sha384-xSLJkhEKM7849dZ1wlsHjRiES2sJAQRfd3V91ZqTJ3F4RhkQopSQX7ER0/dnuMAu";
    script.crossOrigin = "anonymous";
    const cleanup = () => {
      signal?.removeEventListener("abort", abort);
      script.remove();
    };
    const abort = () => {
      cleanup();
      reject(signal.reason);
    };
    signal?.addEventListener("abort", abort, { once: true });
    script.onload = () => {
      cleanup();
      resolve(globalThis.HeliaVerifiedFetch);
    };
    script.onerror = () => {
      cleanup();
      reject(new Error("Could not load Helia. Check your connection or choose a local ZIP."));
    };
    document.head.append(script);
  });
}

async function readDownload(response, signal, onProgress) {
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error("Download failed (HTTP " + response.status + ").");
  }
  if (!response.body) throw new Error("Empty download.");
  const total = response.headers.has("content-encoding") ? 0 : Number(response.headers.get("content-length")) || 0;
  if (total > maxBytes) {
    await response.body.cancel();
    throw new Error("Choose a download of at most 2 GiB.");
  }
  let got = 0;
  const start = performance.now();
  const stream = response.body.pipeThrough(new TransformStream({
    transform(chunk, controller) {
      got += chunk.byteLength;
      if (got > maxBytes) throw new Error("Choose a download of at most 2 GiB.");
      onProgress(got, total, got * 1000 / Math.max(1, performance.now() - start));
      controller.enqueue(chunk);
    },
  }), { signal });
  const blob = await new Response(stream).blob();
  if (!got) throw new Error("Empty download.");
  return blob;
}

export async function downloadSource(link, options = {}) {
  const { signal, onProgress = () => {}, idleMs = 90000 } = options;
  signal?.throwIfAborted();
  const kind = sourceKind(link);
  if (kind === "magnet") {
    const { downloadMagnet } = await import("./webtorrent.js");
    return downloadMagnet(link, options);
  }

  const idle = new AbortController();
  const combined = signal ? AbortSignal.any([signal, idle.signal]) : idle.signal;
  let timer;
  const reset = () => {
    clearTimeout(timer);
    timer = setTimeout(() => idle.abort(new Error("No download progress. Try again or choose a local ZIP.")), idleMs);
  };
  reset();
  try {
    return await downloadFile(link, kind, options, combined, (...args) => {
      reset();
      onProgress(...args);
    });
  } catch (error) {
    combined.throwIfAborted();
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

async function downloadFile(link, kind, { load = loadHelia, fetch = globalThis.fetch }, signal, onProgress) {
  if (kind === "http") {
    const response = await fetch(link, { signal, credentials: "omit", referrerPolicy: "no-referrer" }).catch(() => {
      signal?.throwIfAborted();
      throw new Error("Could not download it. The site may block web downloads. Choose a local file instead.");
    });
    return readDownload(response, signal, onProgress);
  }
  if (kind !== "ipfs") throw new Error("Enter an HTTPS link, a magnet or an IPFS CID.");
  const url = ipfsUrl(link);
  const { createVerifiedFetch } = await load(signal);
  signal?.throwIfAborted();
  // Verify blocks against the CID using HTTPS only. Disable peer discovery and transports.
  const verified = await createVerifiedFetch({
    gateways, routers: [],
    libp2pConfig: { transports: [], peerDiscovery: [], services: {}, addresses: { listen: [] } },
  });
  try {
    signal?.throwIfAborted();
    const response = await verified(url, { signal }).catch(() => {
      signal?.throwIfAborted();
      throw new Error("Could not verify the IPFS download. Check the CID, file path and gateway availability.");
    });
    return await readDownload(response, signal, onProgress);
  } finally {
    await verified.stop();
  }
}
