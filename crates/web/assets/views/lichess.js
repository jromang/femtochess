import { sendFile } from "../api.js";
import {
  $,
  button,
  checkbox,
  modal,
  node,
  notice,
  onceClosed,
  paged,
  row,
  sheet,
  title,
  wrap,
} from "../dom.js";
import { explain } from "../errors.js";
import { t } from "../locale.js";
import { fetchLichess, lichessSource } from "../pgn.js";
import { readStudy } from "../repertoire.js";
import { navigate } from "../router.js";
import { isOwner, store } from "../store.js";
import { destination } from "./import.js";

/** @import { Chapter } from "../pgn.js" */

/** How long Lichess may take, in milliseconds. */
const PATIENCE = 45000;

/** Previews a public game or study of Lichess, and imports the chapters that the player ticks. */
export function lichessImporter() {
  new LichessImport().open();
}

class LichessImport {
  /** @type {Chapter[]} */
  entries = [];
  /** Under what name Lichess's file is kept. */
  name = "";
  busy = false;
  controller = new AbortController();
  link = node("input");
  message = node("small");
  preview = node("div");
  summary = node("small");
  all = checkbox(t("all"));
  load = button(t("preview"), () => this.start());
  save = button(t("import"), () => this.upload(), "");
  actions = row(this.save, this.summary);
  target = destination(t("destination"), store.folder, () => {
    this.message.textContent = "";
    this.render();
  });

  open() {
    const { link, message, all, target } = this;
    link.placeholder = "https://lichess.org/…";
    link.type = "url";
    link.autocomplete = "off";
    link.spellcheck = false;
    link.oninput = () => {
      this.entries = [];
      message.textContent = "";
      this.render();
    };
    message.setAttribute("role", "status");
    all.onchange = () => {
      for (const item of this.entries) if (this.isEligible(item)) item.checked = all.checked;
      this.render();
    };
    modal(
      title("Lichess"),
      wrap("label", "", t("lichess-link"), link),
      row(this.load, message),
      target.label,
      this.actions,
      this.preview,
    );
    onceClosed(() => this.controller.abort());
    this.render();
    link.focus();
  }

  isOpen() {
    return $("modal").open && sheet.contains(this.link) && isOwner();
  }
  /** @param {Chapter} item */
  isEligible(item) {
    return !item.problem && !(item.custom && this.target.folder() === "repertoires");
  }
  selected() {
    return this.entries.filter((item) => this.isEligible(item) && item.checked);
  }

  // ---- What is drawn ----

  update() {
    const { entries, all, busy, link, target } = this;
    const count = this.selected().length;
    const available = entries.filter((item) => this.isEligible(item)).length;
    this.summary.textContent = `${count} / ${entries.length}`;
    all.disabled = busy || !available;
    all.checked = available > 0 && count === available;
    all.indeterminate = count > 0 && count < available;
    this.save.disabled = busy || !count;
    this.load.disabled = busy || !link.value.trim();
    target.select.disabled = link.disabled = busy;
    this.actions.hidden = target.label.hidden = !entries.length;
  }

  /** @param {Chapter} item */
  line(item) {
    const eligible = this.isEligible(item);
    const check = node("input");
    check.type = "checkbox";
    check.checked = eligible && item.checked;
    check.disabled = this.busy || !eligible;
    check.onchange = () => {
      item.checked = check.checked;
      this.update();
    };
    const detail = item.problem ? t(item.problem) : eligible ? item.moves : t("games-only");
    const heading = item.title || `${t("chapter")} ${this.entries.indexOf(item) + 1}`;
    return wrap("label", "", check, wrap("span", "", heading, node("small", detail)));
  }

  render() {
    this.update();
    this.preview.replaceChildren();
    if (!this.entries.length) return;
    this.preview.append(
      wrap("label", "row", this.all, t("all")),
      paged(this.entries, (items) =>
        wrap("div", "update-list", ...items.map((item) => this.line(item))),
      ),
    );
  }

  // ---- What is asked ----

  /** @param {boolean} busy */
  wait(busy) {
    this.busy = busy;
    if (this.isOpen()) this.render();
  }

  async start() {
    if (this.busy) return;
    this.entries = [];
    this.wait(true);
    this.message.textContent = "…";
    const controller = new AbortController();
    const { signal } = controller;
    this.controller = controller;
    const timeout = setTimeout(() => controller.abort(), PATIENCE);
    try {
      const source = lichessSource(this.link.value);
      this.name = source.name;
      this.entries = await fetchLichess(source, signal);
      for (const item of this.entries) item.checked = !item.problem;
      this.message.textContent = "";
    } catch (error) {
      console.warn(error);
      const lost = signal.aborted || error instanceof TypeError;
      this.message.textContent = t(lost ? "lichess-unreachable" : (explain(error) ?? "try-again"));
    } finally {
      clearTimeout(timeout);
      this.wait(false);
    }
  }

  async upload() {
    if (this.busy || !this.isOpen() || !this.selected().length) return;
    const folder = this.target.folder();
    const text = this.selected()
      .map((item) => item.raw)
      .join("\n\n");
    if (folder === "repertoires") {
      try {
        readStudy(text);
      } catch (error) {
        console.warn(error);
        this.message.textContent = t("not-a-repertoire");
        return;
      }
    }
    this.wait(true);
    this.message.textContent = "…";
    try {
      await sendFile(folder, { as: "import", name: this.name }, text, this.controller.signal);
    } catch (error) {
      console.warn(error);
      this.message.textContent = t(explain(error) ?? "try-again");
      return this.wait(false);
    }
    if (!this.isOpen()) return;
    store.folder = folder;
    $("modal").close();
    notice(t("changes-saved"));
    await navigate("Games");
  }
}
