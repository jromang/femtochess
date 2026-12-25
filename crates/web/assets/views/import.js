import { sendFile } from "../api.js";
import { $, button, choose, input, modal, node, notice, row, title } from "../dom.js";
import { Refusal } from "../errors.js";
import { t } from "../locale.js";
import { maxFile } from "../pgn.js";
import { navigate } from "../router.js";
import { store } from "../store.js";

/** @import { Folder } from "../api-types.d.ts" */

/**
 * Where an import goes.
 * @param {string} text
 * @param {Folder} current
 * @param {() => void} [change]
 */
export function destination(text, current, change) {
  const { label, select } = choose(
    text,
    [
      ["games", t("games")],
      ["repertoires", t("repertoire")],
    ],
    current,
    change,
  );
  /** @returns {Folder} */
  const folder = () => (select.value === "repertoires" ? "repertoires" : "games");
  return { label, select, folder };
}

/** The files, and the text pasted, that the player adds to the card. */
export function importer() {
  const files = input("PGN");
  files.type = "file";
  files.accept = ".pgn";
  files.multiple = true;
  const pasted = node("textarea");
  pasted.placeholder = "PGN";
  pasted.rows = 5;
  const target = destination(t("import"), store.tab === "Train" ? "games" : store.folder);
  async function upload() {
    const items = [...(files.files ?? [])];
    if (pasted.value) items.push(new File([pasted.value], "game.pgn"));
    if (!items.length) throw new Refusal("choose-a-file");
    const folder = target.folder();
    for (const file of items) {
      if (!file.size || file.size > maxFile) throw new Refusal("file-too-large");
      // What a FAT card accepts.
      const name = file.name.replace(/\.pgn$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_");
      await sendFile(folder, { as: "import", name: name.slice(0, 80) || "game" }, file);
    }
    store.folder = folder;
    $("modal").close();
    notice(t("changes-saved"));
    await navigate("Games");
  }
  modal(title(t("import")), files, pasted, target.label, row(button(t("import"), upload, "")));
}
