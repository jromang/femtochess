import {
  ask,
  catalogue,
  command,
  forgetPrograms,
  hasPrograms,
  installRom,
  knownRoms,
  playable,
} from "../api.js";
import { hex } from "../backup.js";
import { button, input, modal, node, onceClosed, row, run, title } from "../dom.js";
import { Refusal, refusals } from "../errors.js";
import { t } from "../locale.js";
import { navigate } from "../router.js";
import { store } from "../store.js";

/** The gateway that the player agrees to, for a file named by its content. */
const GATEWAY = "https://gateway.pinata.cloud/ipfs/";

/**
 * The address to download, once the player agrees to what a gateway learns; nothing if they do not.
 * @param {string} link
 * @param {(link: string) => string | null} kind
 */
function address(link, kind) {
  if (kind(link) === "ipfs") {
    const path = link.replace(/^(ipfs:\/\/|\/ipfs\/)/i, "");
    const isPath = /^(Qm[1-9A-HJ-NP-Za-km-z]{44}|b[a-z2-7]{20,})(\/[^?#\\]*)?$/.test(path);
    if (!isPath || path.includes("..")) throw new Refusal("rom-link-invalid");
    return confirm(t("share-cid")) ? GATEWAY + path : null;
  }
  if (!/^https:\/\/[^/]/i.test(link)) throw new Refusal("rom-link-invalid");
  return link;
}

/** Finds the player's ROMs in files, folders and archives, and installs the complete sets. */
export async function romImporter() {
  const { scanFiles } = await import("../roms.js");
  const { sha256 } = await import("../hash.min.js");
  const file = input("ROM / ZIP");
  file.type = "file";
  file.multiple = true;
  const folder = input("ROM");
  folder.type = "file";
  folder.webkitdirectory = true;
  const url = input("https://… · ipfs://…");
  const link = node("a", "HTTPS · IPFS · WebTorrent ↗");
  link.href = "https://jromang.github.io/femtochess/#rom-link";
  link.target = "_blank";
  link.rel = "noreferrer";
  const progress = node("p"),
    results = node("div");
  const { signal, abort } = abortable();
  const say = (/** @type {string} */ text) => {
    progress.textContent = text;
  };

  /** The files chosen, and the one behind the link. */
  async function gather() {
    /** @type {Blob[]} */
    const files = [...(file.files ?? []), ...(folder.files ?? [])];
    if (!url.value) return files;
    const { downloadSource, sourceKind } = await import("../sources.js");
    const source = address(url.value.trim(), sourceKind);
    if (!source) return null;
    const onProgress = (/** @type {number} */ bytes) => say(`${Math.floor(bytes / 1024)} KiB`);
    const blob = await downloadSource(source, { signal, onProgress }).catch((cause) => {
      throw signal.aborted ? cause : new Refusal("download-failed", { cause });
    });
    return [...files, new File([blob], "download.zip")];
  }
  async function scan() {
    say("…");
    const roms = await knownRoms(signal);
    const files = await gather();
    if (!files) return;
    const found = await scanFiles(
      files,
      roms,
      (done, total) => say(`${done} / ${total}`),
      async (bytes) => hex(sha256(bytes)),
    );
    const chips = new Map(found.map(({ rom, bytes }) => [rom.sha256, bytes]));
    results.replaceChildren();
    say(`${chips.size} ROMs`);
    const programs = (await catalogue()).filter(playable);
    const installed = new Set(programs.map((m) => m.archive));
    // Several sets may share a chip, which is found once.
    const sets = new Set(roms.filter((r) => chips.has(r.sha256)).map((r) => r.set));
    /** @type {(() => Promise<void>)[]} */
    const installs = [];
    for (const set of sets) {
      const members = roms.filter((r) => r.set === set);
      const parts = members.flatMap((r) => chips.get(r.sha256) ?? []);
      const line = row(node("span", `${members[0].name} · ${parts.length}/${members.length}`));
      if (installed.has(set)) line.append(node("small", t("installed")));
      else if (parts.length === members.length) {
        const install = async () => {
          if (control.disabled) return;
          await installRom(set, new Blob(parts));
          forgetPrograms();
          control.disabled = true;
          control.textContent = "✓";
        };
        const control = button(t("import"), install);
        line.append(control);
        installs.push(install);
      }
      results.append(line);
    }
    if (installs.length > 1)
      results.prepend(
        button(t("all"), async () => {
          for (const [i, install] of installs.entries()) {
            if (signal.aborted) break;
            say(`${i + 1} / ${installs.length}`);
            await install();
          }
        }),
      );
  }
  const search = button(t("search"), scan, "");
  const { direct, cancel, follow } = cardImport(url, signal, search, results, say);
  modal(
    title(t("vintage")),
    file,
    folder,
    url,
    row(search, direct, cancel, link),
    node("p", t("rom-link-help")),
    progress,
    results,
  );
  run(follow);
  onceClosed(() => {
    abort();
    // The collection shows what was just installed.
    if (store.tab === "Vintage" && !hasPrograms()) run(() => navigate("Vintage"));
  });
}

/** @param {HTMLInputElement} url @param {AbortSignal} signal
 * @param {HTMLButtonElement} search @param {HTMLElement} results
 * @param {(text:string)=>void} say */
function cardImport(url, signal, search, results, say) {
  const cancel = button(t("cancel"), () => command("cancelRomImport"));
  const direct = button(t("rom-direct"), async () => {
    const source = address(url.value.trim(), () => "https");
    if (!source || !confirm(t("rom-direct-confirm"))) return;
    await command({ importRoms: { url: source } });
    url.value = "";
    results.replaceChildren();
    await follow();
  });
  cancel.hidden = true;
  async function follow() {
    try {
      while (!signal.aborted) {
        const status = await ask("romImport");
        if (signal.aborted || status === "idle") return;
        if (status === "cancelled") {
          say(t("rom-cancelled"));
          return;
        }
        if ("failed" in status) {
          say(t(refusals[status.failed]));
          return;
        }
        if ("finished" in status) {
          const { installed, existing } = status.finished;
          forgetPrograms();
          const names = new Map((await catalogue()).map((p) => [p.archive, p.name]));
          say(
            `${t("rom-finished")} · ${installed.length} ${t("installed")} · ${existing.length} ${t("rom-existing")}`,
          );
          results.replaceChildren(
            ...[...installed, ...existing].map((set) =>
              row(
                node("span", names.get(set) ?? set),
                node("small", installed.includes(set) ? t("installed") : t("rom-existing")),
              ),
            ),
          );
          return;
        }
        cancel.hidden = false;
        direct.disabled = search.disabled = true;
        if ("downloading" in status)
          say(`${t("rom-fetch")} · ${Math.floor(status.downloading / 1024)} KiB`);
        if ("scanning" in status)
          say(`${t("search")} · ${status.scanning.entries} · ${status.scanning.chips} ROM`);
        if ("installing" in status)
          say(`${t("rom-install")} · ${status.installing.done} / ${status.installing.total}`);
        await new Promise((resolve) => setTimeout(resolve, 500));
      }
    } finally {
      cancel.hidden = true;
      direct.disabled = search.disabled = false;
    }
  }
  return { direct, cancel, follow };
}

function abortable() {
  const controller = new AbortController();
  return { signal: controller.signal, abort: () => controller.abort() };
}
