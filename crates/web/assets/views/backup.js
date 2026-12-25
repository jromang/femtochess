import {
  forgetPrograms,
  installRom,
  knownRoms,
  listFiles,
  listPersonal,
  openFile,
  openPersonal,
  sizeOf,
  writeFile,
  writeRecord,
} from "../api.js";
import {
  collections,
  createBackup,
  isCollection,
  mergedData,
  previewBackup,
  romName,
} from "../backup.js";
import {
  button,
  checkbox,
  download,
  input,
  joined,
  modal,
  node,
  onceClosed,
  row,
  title,
  wrap,
} from "../dom.js";
import { explain, Refusal } from "../errors.js";
import { t } from "../locale.js";
import { maxFile } from "../pgn.js";
import { navigate } from "../router.js";
import { isOwner, save, store, stored } from "../store.js";

/** @import { Found, Kind, Local, Meta } from "../backup.js" */

/** @returns {Local} */
const local = () => ({
  profiles: stored("profiles"),
  notes: stored("notes"),
  headers: stored("headers"),
});

/** @param {string} text */
function option(text) {
  const box = checkbox(text);
  return { box, label: wrap("label", "row", box, text) };
}

/** Saves the card's files and what this browser keeps, and brings them back. */
export function backups() {
  new Backups().open();
}

class Backups {
  controller = new AbortController();
  signal = this.controller.signal;
  progress = node("p", "", "muted");
  /** What the archive holds, or what could not be read. */
  summary = node("div");
  config = option(t("device-settings-and-progress"));
  roms = option(t("personal-roms"));
  file = input("ZIP");
  saving = button(t("download-zip"), () => this.task(() => this.download()), "");
  preview = button(t("preview"), () => this.task(() => this.inspect()));

  open() {
    const { file, preview, progress, summary } = this;
    file.type = "file";
    file.accept = ".zip";
    preview.disabled = true;
    file.onchange = () => {
      preview.disabled = !file.files?.length;
      summary.replaceChildren();
      progress.textContent = "";
    };
    modal(
      title(t("backup")),
      node("p", t("backup-contents")),
      node("small", "ZIP ≤ 64 MiB · 2 048 PGN · 16 MiB / PGN"),
      wrap(
        "details",
        "",
        node("summary", t("include-in-zip")),
        this.config.label,
        this.roms.label,
        node("small", t("zip-is-private")),
      ),
      row(this.saving),
      node("h3", t("restore")),
      file,
      row(preview),
      progress,
      summary,
    );
    onceClosed(() => this.controller.abort());
  }

  isActive() {
    return !this.signal.aborted && isOwner();
  }
  /** Ends what is under way once the dialog is closed, or the board plays online. */
  check() {
    if (!this.isActive()) throw new DOMException("cancelled", "AbortError");
  }

  /** @param {() => Promise<void>} action */
  async task(action) {
    const inputs = [this.config.box, this.roms.box, this.saving, this.preview, this.file];
    for (const control of inputs) control.disabled = true;
    this.progress.textContent = "…";
    this.summary.replaceChildren();
    try {
      await action();
    } catch (error) {
      if (!this.signal.aborted) {
        console.warn(error);
        this.progress.textContent = t(explain(error) ?? "invalid-request");
      }
    } finally {
      for (const control of inputs) control.disabled = false;
      this.preview.disabled = !this.file.files?.length;
    }
  }

  // ---- The card ----

  /**
   * @param {boolean} config
   * @param {boolean} roms
   */
  async inventory(config, roms) {
    const paths = [];
    for (const folder of collections) {
      const names = await listFiles(folder, () => this.isActive());
      this.check();
      paths.push(...names.map((name) => `${folder}/${name}`));
    }
    for (const kind of /** @type {const} */ (["config", "roms"])) {
      if (!(kind === "config" ? config : roms)) continue;
      this.check();
      paths.push(...(await listPersonal(kind)).map((name) => `${kind}/${name}`));
    }
    return paths;
  }

  /**
   * @param {Kind} folder
   * @param {string} name
   */
  async read(folder, name) {
    this.check();
    const { signal } = this;
    const response = isCollection(folder)
      ? await openFile(folder, name, signal)
      : await openPersonal(folder, folder === "roms" ? romName(name) : name, signal);
    const size = sizeOf(response);
    if (!(size > 0 && size <= maxFile)) {
      await response.body?.cancel();
      throw new Refusal("file-too-large");
    }
    return new Uint8Array(await response.arrayBuffer());
  }

  /** @param {Found} file */
  async write({ folder, name, data }) {
    const { signal } = this;
    let done;
    if (isCollection(folder))
      done = (await writeFile(folder, name, data, { signal })).name === name;
    else if (folder === "config") done = await writeRecord(name, data, signal);
    else {
      done = await installRom(romName(name), data, signal);
      forgetPrograms();
    }
    if (!done) throw new Refusal("request-refused");
  }

  // ---- What the dialog does ----

  async download() {
    const archive = await import("../roms.js");
    const paths = await this.inventory(this.config.box.checked, this.roms.box.checked);
    let count = 0;
    const data = await createBackup(archive, paths, local(), async (folder, name) => {
      this.progress.textContent = joined(`${++count} / ${paths.length}`, name);
      try {
        return await this.read(folder, name);
      } catch (error) {
        this.summary.append(node("p", `${folder}/${name}`));
        throw error;
      }
    });
    this.check();
    const day = new Date().toISOString().slice(0, 10);
    download(`FemtoChess-${day}.zip`, data, "application/zip");
    this.progress.textContent = joined(
      `${t("files")} ${paths.length}`,
      `${Math.ceil(data.length / 1024)} KiB`,
    );
  }

  async inspect() {
    const [source] = this.file.files ?? [];
    if (!source) return;
    const { meta, files } = await previewBackup(
      await import("../roms.js"),
      source,
      (config, roms) => this.inventory(config, roms),
      (folder, name) => this.read(folder, name),
      () => knownRoms(this.signal),
    );
    this.check();
    const names = Object.keys(meta.profiles);
    const mine = local().profiles;
    const profiles = names.filter((name) => !Object.hasOwn(mine, name));
    const count = (/** @type {Found["state"]} */ state) =>
      files.filter((file) => file.state === state).length;
    this.progress.textContent = joined(
      `${t("new-files")} ${count("new")}`,
      `${t("identical")} ${count("same")}`,
      `${t("conflicts")} ${count("conflict")}`,
      `${t("profiles")} ${profiles.length} / ${names.length}`,
    );
    const signs = { new: "+ ", same: "= ", conflict: "× " };
    const contents = wrap(
      "details",
      "",
      node("summary", t("contents")),
      ...files.map((file) => node("p", signs[file.state] + file.path)),
      ...names.map((name) =>
        node("p", (profiles.includes(name) ? "+ " : "× ") + joined(t("profiles"), name)),
      ),
    );
    this.summary.append(contents, ...this.restoration(meta, files, profiles.length));
  }

  /**
   * The files that the player may bring back. Records and ROMs only on request.
   * @param {Meta} meta
   * @param {Found[]} files
   * @param {number} profiles How many are new.
   */
  restoration(meta, files, profiles) {
    const added = files.filter((file) => file.state === "new");
    /** @type {Map<Kind, ReturnType<typeof option>>} */
    const choices = new Map();
    for (const [kind, text] of /** @type {const} */ ([
      ["config", t("device-settings-and-progress")],
      ["roms", t("personal-roms")],
    ])) {
      const count = added.filter((file) => file.folder === kind).length;
      if (!count) continue;
      const choice = option(text);
      choice.label.append(` (${count})`);
      choices.set(kind, choice);
    }
    const chosen = () =>
      added.filter(({ folder }) => isCollection(folder) || choices.get(folder)?.box.checked);
    const matching = files.filter((file) => file.state === "same");
    const restore = button(
      t("restore"),
      () => this.task(() => this.restore(meta, chosen(), matching, profiles)),
      "",
    );
    const update = () => {
      restore.disabled = !matching.length && !profiles && !chosen().length;
    };
    for (const { box } of choices.values()) box.onchange = update;
    update();
    return [
      ...(choices.size ? [node("small", t("optional-files"))] : []),
      ...Array.from(choices.values(), ({ label }) => label),
      node("p", t("restore-keeps")),
      restore,
    ];
  }

  /**
   * @param {Meta} meta
   * @param {Found[]} chosen
   * @param {Found[]} matching
   * @param {number} profiles
   */
  async restore(meta, chosen, matching, profiles) {
    const accepted = [...matching];
    const failed = [];
    // Install ROMs before game preferences which can select one of them.
    chosen.sort((a, b) => Number(a.folder === "config") - Number(b.folder === "config"));
    for (const [i, file] of chosen.entries()) {
      this.check();
      this.progress.textContent = joined(`${i + 1} / ${chosen.length}`, file.name);
      try {
        await this.write(file);
        accepted.push(file);
      } catch (error) {
        this.check();
        console.warn(error);
        failed.push(file.path);
      }
    }
    this.check();
    for (const [key, value] of Object.entries(mergedData(meta, accepted, local())))
      save(key, value);
    this.progress.textContent = joined(
      `${t("restored")} ${accepted.length - matching.length} / ${chosen.length}`,
      `${t("profiles")} ${profiles}`,
    );
    if (failed.length)
      this.summary.append(node("p", t("not-restored")), ...failed.map((path) => node("p", path)));
    const { tab } = store;
    if (this.isActive() && (tab === "Games" || tab === "Settings")) await navigate(tab);
  }
}
