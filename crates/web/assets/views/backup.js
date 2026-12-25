import { api, knownRoms, listFiles, request } from "../api.js";
import {
  collections,
  createBackup,
  hex,
  maxFile,
  mergedData,
  previewBackup,
  romName,
} from "../backup.js";
import { $, button, download, input, modal, node, row, title, wrap } from "../dom.js";
import { explain, Refusal } from "../errors.js";
import { t } from "../locale.js";
import { navigate } from "../router.js";
import { save, store, stored } from "../store.js";

export function backups() {
  const inputZip = input("ZIP");
  inputZip.type = "file";
  inputZip.accept = ".zip";
  const progress = node("p", "", "muted"),
    summary = node("div");
  const controller = new AbortController(),
    signal = controller.signal;
  const local = () => ({
    profiles: stored("profiles"),
    notes: stored("notes"),
    headers: stored("headers"),
  });
  const current = () => !signal.aborted && !store.state.guest && !store.state.online;
  const active = () => {
    if (!current()) throw Error("cancelled");
  };
  function option(label) {
    const box = input(label);
    box.type = "checkbox";
    return wrap("label", "row", box, label);
  }
  const includeConfig = option(t("device-settings-and-progress"));
  const includeRoms = option(t("personal-roms"));
  async function inventory(config, roms) {
    const paths = [];
    for (const folder of collections) {
      const names = await listFiles(folder, current);
      active();
      paths.push(...names.map((name) => folder + "/" + name));
    }
    for (const folder of ["config", "roms"]) {
      if (!(folder === "config" ? config : roms)) continue;
      active();
      const names = await api("personal", undefined, {
        "X-Collection": folder,
      });
      paths.push(...names.map((name) => folder + "/" + name));
    }
    return paths;
  }
  async function read(folder, name) {
    active();
    const response = !collections.includes(folder)
      ? await request(
          "record",
          undefined,
          {
            "X-Collection": folder,
            "X-Name": folder === "roms" ? romName(name) : name,
          },
          signal,
        )
      : await request("file", name, { "X-Collection": folder }, signal);
    const length = Number(response.headers.get("content-length"));
    if (!(length > 0 && length <= maxFile)) {
      await response.body.cancel();
      throw new Refusal("file-too-large");
    }
    return new Uint8Array(await response.arrayBuffer());
  }
  function task(action) {
    return async () => {
      includeConfig.firstChild.disabled = includeRoms.firstChild.disabled = true;
      saveZip.disabled = inspect.disabled = inputZip.disabled = true;
      progress.textContent = "…";
      summary.replaceChildren();
      try {
        await action();
      } catch (error) {
        if (!signal.aborted) {
          console.warn(error);
          progress.textContent = t(explain(error) ?? "invalid-request");
        }
      } finally {
        includeConfig.firstChild.disabled = includeRoms.firstChild.disabled = false;
        saveZip.disabled = inputZip.disabled = false;
        inspect.disabled = !inputZip.files.length;
      }
    };
  }
  const saveZip = button(
    t("download-zip"),
    task(async () => {
      const archive = await import("../roms.js");
      const paths = await inventory(
        includeConfig.firstChild.checked,
        includeRoms.firstChild.checked,
      );
      let count = 0;
      const data = await createBackup(archive, paths, local(), async (folder, name) => {
        progress.textContent = ++count + " / " + paths.length + " · " + name;
        try {
          return await read(folder, name);
        } catch (error) {
          summary.append(node("p", folder + "/" + name));
          throw error;
        }
      });
      active();
      download(
        "FemtoChess-" + new Date().toISOString().slice(0, 10) + ".zip",
        data,
        "application/zip",
      );
      progress.textContent =
        t("files") + " " + paths.length + " · " + Math.ceil(data.length / 1024) + " KiB";
    }),
    "",
  );
  const inspect = button(
    t("preview"),
    task(async () => {
      const archive = await import("../roms.js");
      const preview = await previewBackup(archive, inputZip.files[0], inventory, read, () =>
        knownRoms(signal),
      );
      active();
      const { meta, files } = preview,
        additions = files.filter((f) => f.state === "new");
      const matching = files.filter((f) => f.state === "same"),
        conflicts = files.filter((f) => f.state === "conflict");
      const profileNames = Object.keys(meta.profiles);
      const profiles = stored("profiles");
      const newProfiles = profileNames.filter((name) => !Object.hasOwn(profiles, name));
      progress.textContent = [
        t("new-files") + " " + additions.length,
        t("identical") + " " + matching.length,
        t("conflicts") + " " + conflicts.length,
        t("profiles") + " " + newProfiles.length + " / " + profileNames.length,
      ].join(" · ");
      const details = wrap("details", "", node("summary", t("contents")));
      for (const file of files)
        details.append(
          node("p", { new: "+ ", same: "= ", conflict: "× " }[file.state] + file.path),
        );
      for (const name of profileNames)
        details.append(
          node("p", (newProfiles.includes(name) ? "+ " : "× ") + t("profiles") + " · " + name),
        );
      const extras = [];
      const choices = new Map();
      for (const [folder, label] of [
        ["config", t("device-settings-and-progress")],
        ["roms", t("personal-roms")],
      ]) {
        const count = additions.filter((f) => f.folder === folder).length;
        if (count) {
          const labelBox = option(label);
          labelBox.append(" (" + count + ")");
          choices.set(folder, labelBox.firstChild);
          extras.push(labelBox);
        }
      }
      if (extras.length) extras.unshift(node("small", t("optional-files")));
      const restore = button(
        t("restore"),
        task(async () => {
          const accepted = [...matching],
            failed = [];
          const selected = additions.filter(
            (f) => collections.includes(f.folder) || choices.get(f.folder)?.checked,
          );
          // Install ROMs before game preferences which can select one of them.
          selected.sort((a, b) => Number(a.folder === "config") - Number(b.folder === "config"));
          for (const [i, file] of selected.entries()) {
            active();
            progress.textContent = i + 1 + " / " + selected.length + " · " + file.name;
            try {
              if (!collections.includes(file.folder)) {
                const rom = file.folder === "roms";
                const response = await request(
                  rom ? "rom" : "record",
                  file.data,
                  {
                    "X-Name": rom ? romName(file.name) : file.name,
                  },
                  signal,
                );
                if ((await response.json()) !== true) throw new Refusal("request-refused");
                if (rom) store.collection = null;
                accepted.push(file);
                continue;
              }
              const header = hex(new TextEncoder().encode(file.name));
              const response = await request(
                file.folder,
                file.data,
                { "X-Restore-Name": header },
                signal,
              );
              if ((await response.json()).name !== file.name) throw new Refusal("request-refused");
              accepted.push(file);
            } catch (error) {
              active();
              console.warn(error);
              failed.push(file.path);
            }
          }
          active();
          const merged = mergedData(meta, accepted, local());
          for (const [key, value] of Object.entries(merged)) save(key, value);
          progress.textContent =
            t("restored") +
            " " +
            (accepted.length - matching.length) +
            " / " +
            selected.length +
            " · " +
            t("profiles") +
            " " +
            newProfiles.length;
          if (failed.length)
            summary.append(node("p", t("not-restored")), ...failed.map((path) => node("p", path)));
          if (current() && (store.tab === "Games" || store.tab === "Settings"))
            await navigate(store.tab);
        }),
        "",
      );
      summary.append(details, ...extras, node("p", t("restore-keeps")), restore);
      const update = () => {
        restore.disabled =
          !matching.length &&
          !newProfiles.length &&
          !additions.some((f) => collections.includes(f.folder) || choices.get(f.folder)?.checked);
      };
      for (const box of choices.values()) box.onchange = update;
      update();
    }),
  );
  inspect.disabled = true;
  inputZip.onchange = () => {
    inspect.disabled = !inputZip.files.length;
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
      includeConfig,
      includeRoms,
      node("small", t("zip-is-private")),
    ),
    row(saveZip),
    node("h3", t("restore")),
    inputZip,
    row(inspect),
    progress,
    summary,
  );
  $("modal").addEventListener("close", () => controller.abort(), {
    once: true,
  });
}
