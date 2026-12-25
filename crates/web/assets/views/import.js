import { api, request } from "../api.js";
import {
  $,
  button,
  choose,
  input,
  modal,
  node,
  notice,
  paged,
  row,
  sheet,
  title,
  wrap,
} from "../dom.js";
import { explain, Refusal } from "../errors.js";
import { t } from "../locale.js";
import { fetchLichess, lichessSource } from "../pgn.js";
import { readStudy } from "../repertoire.js";
import { navigate } from "../router.js";
import { store } from "../store.js";

export function lichessImporter() {
  const link = node("input");
  link.placeholder = "https://lichess.org/…";
  link.type = "url";
  link.autocomplete = "off";
  link.spellcheck = false;
  const dialog = $("modal"),
    preview = node("div"),
    message = node("small");
  message.setAttribute("role", "status");
  const destination = choose(
    t("destination"),
    [
      ["games", t("games")],
      ["repertoires", t("repertoire")],
    ],
    store.gameFolder,
    () => {
      message.textContent = "";
      render();
    },
  );
  const target = destination.lastChild;
  const load = button(t("preview"), start);
  const save = button(t("import"), upload, "");
  const summary = node("small");
  const actions = row(save, summary);
  const all = input(t("all"));
  all.type = "checkbox";
  let source,
    entries = [],
    controller,
    busy = false;
  const visible = () =>
    dialog.open && sheet.contains(link) && store.state && !store.state.online && !store.state.guest;
  const eligible = (item) => !item.problem && !(target.value === "repertoires" && item.custom);
  const selected = () => entries.filter((item) => eligible(item) && item.checked);

  function update() {
    const count = selected().length;
    const available = entries.filter(eligible).length;
    summary.textContent = count + " / " + entries.length;
    all.disabled = busy || !available;
    all.checked = available > 0 && count === available;
    all.indeterminate = count > 0 && count < available;
    save.disabled = busy || !count;
    load.disabled = busy || !link.value.trim();
    target.disabled = busy;
    link.disabled = busy;
    actions.hidden = destination.hidden = !entries.length;
  }
  function render() {
    update();
    preview.replaceChildren();
    if (!entries.length) return;
    preview.append(
      wrap("label", "row", all, t("all")),
      paged(entries, (items) => {
        const list = node("div", "", "update-list");
        for (const item of items) {
          const check = node("input");
          check.type = "checkbox";
          check.checked = eligible(item) && item.checked;
          check.disabled = busy || !eligible(item);
          check.onchange = () => {
            item.checked = check.checked;
            update();
          };
          const detail = item.problem
            ? t(item.problem)
            : eligible(item)
              ? item.moves
              : t("games-only");
          list.append(
            wrap(
              "label",
              "",
              check,
              wrap(
                "span",
                "",
                item.title || t("chapter") + " " + (entries.indexOf(item) + 1),
                node("small", detail),
              ),
            ),
          );
        }
        return list;
      }),
    );
  }
  all.onchange = () => {
    for (const item of entries) if (eligible(item)) item.checked = all.checked;
    render();
  };
  link.oninput = () => {
    entries = [];
    message.textContent = "";
    render();
  };
  async function start() {
    if (busy) return;
    entries = [];
    busy = true;
    render();
    message.textContent = "…";
    controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 45000);
    try {
      source = lichessSource(link.value);
      entries = await fetchLichess(source, controller.signal);
      for (const item of entries) item.checked = !item.problem;
      message.textContent = "";
    } catch (e) {
      message.textContent = t(
        e instanceof TypeError || controller.signal.aborted
          ? "lichess-unreachable"
          : (explain(e) ?? "lichess-unreachable"),
      );
    } finally {
      clearTimeout(timeout);
      busy = false;
      if (visible()) render();
    }
  }
  async function upload() {
    if (busy || !visible() || !selected().length) return;
    const folder = target.value;
    const text = selected()
      .map((item) => item.raw)
      .join("\n\n");
    if (folder === "repertoires") {
      try {
        readStudy(text);
      } catch {
        message.textContent = t("not-a-repertoire");
        return;
      }
    }
    busy = true;
    render();
    message.textContent = "…";
    try {
      const response = await request(folder, text, { "X-Name": source.name }, controller.signal);
      await response.json();
    } catch (error) {
      console.warn(error);
      busy = false;
      if (visible()) {
        message.textContent = t(explain(error) ?? "invalid-request");
        render();
      }
      return;
    }
    if (!visible()) return;
    store.gameFolder = folder;
    dialog.close();
    notice(t("changes-saved"));
    await navigate("Games");
  }
  modal(
    title("Lichess"),
    wrap("label", "", t("lichess-link"), link),
    row(load, message),
    destination,
    actions,
    preview,
  );
  dialog.addEventListener("close", () => controller?.abort(), { once: true });
  render();
  link.focus();
}

export function importer() {
  const files = input("PGN");
  files.type = "file";
  files.accept = ".pgn";
  files.multiple = true;
  const pasted = node("textarea");
  pasted.placeholder = "PGN";
  pasted.rows = 5;
  const destination = choose(
    t("import"),
    [
      ["games", t("games")],
      ["repertoires", t("repertoire")],
    ],
    store.tab === "Train" ? "games" : store.gameFolder,
  );
  modal(
    title(t("import")),
    files,
    pasted,
    destination,
    row(
      button(
        t("import"),
        async () => {
          const items = [...files.files];
          if (pasted.value) items.push(new File([pasted.value], "game.pgn"));
          if (!items.length) throw new Refusal("choose-a-file");
          for (const file of items)
            await api(destination.lastChild.value, file, {
              "X-Name":
                file.name
                  .replace(/\.pgn$/i, "")
                  .replace(/[^a-zA-Z0-9_-]/g, "_")
                  .slice(0, 80) || "game",
            });
          store.gameFolder = destination.lastChild.value;
          $("modal").close();
          notice(t("changes-saved"));
          await navigate("Games");
        },
        "",
      ),
    ),
  );
}
