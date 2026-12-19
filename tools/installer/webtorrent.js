// The installer stays a static page. Only load the WebRTC client after an explicit click.
async function loadClient() {
  try {
    return (await import("https://cdn.jsdelivr.net/npm/webtorrent@3.0.21/dist/webtorrent.min.js")).default;
  } catch {
    throw new Error("Could not load WebTorrent. Check your connection or choose a local ZIP.");
  }
}

export function sharedMagnet(hash) {
  const link = new URLSearchParams(hash.slice(1)).get("magnet") ?? "";
  return /^magnet:\?/i.test(link) ? link : "";
}

// Pass only the v1 hash and secure WebSocket trackers. In particular, never fetch a
// metadata URL (xs) or web seed from a shared link.
export function browserMagnet(link) {
  if (!/^magnet:\?/i.test(link)) throw new Error("Invalid magnet link.");
  const params = new URLSearchParams(link.slice(8));
  const xt = params.getAll("xt").find((value) => /^urn:btih:([a-f0-9]{40}|[a-z2-7]{32})$/i.test(value));
  if (!xt) throw new Error("This magnet needs a BitTorrent v1 info hash.");
  const trackers = params.getAll("tr").filter((url) => {
    try {
      const t = new URL(url);
      return t.protocol === "wss:" && !t.username && !t.password && !t.hash;
    } catch {
      return false;
    }
  });
  if (!trackers.length) throw new Error("This magnet needs a secure WebTorrent tracker (wss://).");
  return "magnet:?xt=urn:btih:" + xt.slice(9) + trackers.map((t) => "&tr=" + encodeURIComponent(t)).join("");
}

export async function downloadMagnet(link, {
  signal, onProgress = () => {}, load = loadClient, idleMs = 90000,
} = {}) {
  const magnet = browserMagnet(link);
  signal?.throwIfAborted();
  let client, timer, progress, abort;
  try {
    return await new Promise((resolve, reject) => {
      abort = () => reject(signal.reason);
      signal?.addEventListener("abort", abort, { once: true });
      const resetTimeout = () => {
        clearTimeout(timer);
        timer = setTimeout(() => reject(new Error(
          "No progress. Check that a WebRTC peer is sharing the ZIP, or choose a local file.",
        )), idleMs);
      };
      resetTimeout();
      load().then((WebTorrent) => {
        if (!timer) return; // Cancelled or timed out while loading the module.
        if (!WebTorrent.WEBRTC_SUPPORT) throw new Error("This browser does not support WebRTC.");
        client = new WebTorrent({ webSeeds: false });
        const failed = () => reject(new Error("WebTorrent transfer failed. Try again or choose a local ZIP."));
        client.on("error", failed);
        const torrent = client.add(magnet, { deselect: true, destroyStoreOnDestroy: true });
        torrent.on("error", failed);
        torrent.once("metadata", () => {
          if (torrent.files.length !== 1 || !/\.zip$/i.test(torrent.files[0].name)) {
            return reject(new Error("Choose a torrent containing exactly one ZIP file."));
          }
          if (!Number.isSafeInteger(torrent.length) || torrent.length <= 0 || torrent.length > 2 ** 31) {
            return reject(new Error("The ZIP must be nonempty and at most 2 GiB."));
          }
          resetTimeout();
          const file = torrent.files[0];
          const report = () => onProgress(torrent.downloaded, torrent.length, torrent.downloadSpeed, torrent.numPeers);
          report();
          progress = setInterval(report, 500);
          torrent.on("download", resetTimeout);
          torrent.once("done", async () => {
            try {
              const blob = await new Response(file.stream()).blob();
              if (blob.size !== torrent.length) throw new Error("Incomplete ZIP.");
              resolve(blob);
            } catch {
              reject(new Error("Could not read the downloaded ZIP."));
            }
          });
          file.select();
        });
      }).catch(reject);
    });
  } finally {
    clearInterval(progress);
    clearTimeout(timer);
    timer = null;
    signal?.removeEventListener("abort", abort);
    client?.destroy();
  }
}
