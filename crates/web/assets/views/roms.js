import { catalogue, forgetPrograms, hasPrograms, installRom, knownRoms } from "../api.js";
import { hex } from "../backup.js";
import { button, input, modal, node, onceClosed, row, run, title } from "../dom.js";
import { Refusal } from "../errors.js";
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
  if (!URL.canParse(link) || new URL(link).protocol !== "https:")
    throw new Refusal("rom-link-invalid");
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
    const programs = (await catalogue()).filter((m) => m.installed);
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
  modal(
    title(t("vintage")),
    file,
    folder,
    url,
    row(button(t("search"), scan, ""), link),
    node("p", t("rom-link-help")),
    progress,
    results,
  );
  onceClosed(() => {
    abort();
    // The collection shows what was just installed.
    if (store.tab === "Vintage" && !hasPrograms()) run(() => navigate("Vintage"));
  });
}

function abortable() {
  const controller = new AbortController();
  return { signal: controller.signal, abort: () => controller.abort() };
}
