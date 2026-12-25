import { languages, translate } from "./locale.js";

export const locale = languages.includes(navigator.language.slice(0, 2))
  ? navigator.language.slice(0, 2)
  : "en";

export const t = (key) => translate(locale, key);

export const $ = (id) => document.getElementById(id);

export const node = (tag, text = "", cls = "") => {
  const el = document.createElement(tag);
  el.className = cls;
  el.textContent = String(text ?? "");
  return el;
};

export const wrap = (kind, cls, ...kids) => {
  const el = node(kind, "", cls);
  el.append(...kids);
  return el;
};

export const row = (...kids) => wrap("div", "row", ...kids);

export const panel = $("panel"),
  page = $("page"),
  sheet = $("sheet"),
  board = $("board");

export function button(text, action, cls = "quiet") {
  const el = node("button", t(text), cls);
  el.type = "button";
  el.onclick = () => run(action);
  return el;
}

export const title = (text) => node("h2", t(text));

export const input = (placeholder = "", value = "") => {
  const el = node("input");
  el.placeholder = t(placeholder);
  el.value = value;
  el.setAttribute("aria-label", el.placeholder);
  return el;
};

export function choose(label, entries, value, change) {
  const select = node("select");
  for (const [id, name] of entries)
    select.add(new Option(t(name), id, false, String(value) === String(id)));
  if (change) select.onchange = () => run(() => change(select.value));
  return wrap("label", "", t(label), select);
}

export const indexed = (list) => list.map((name, i) => [i, name]);

let timer;

export function notice(msg) {
  clearTimeout(timer);
  $("notice").hidden = false;
  $("notice").textContent = t(msg);
  timer = setTimeout(() => ($("notice").hidden = true), 3800);
}

export async function run(action) {
  try {
    await action();
  } catch (error) {
    console.warn(error);
    $("modal").close();
    notice("Invalid file or request");
  }
}

export function modal(...kids) {
  sheet.replaceChildren(...kids);
  $("modal").showModal();
}

export function download(name, data, type = "application/x-chess-pgn") {
  const link = node("a");
  link.download = name;
  link.href = URL.createObjectURL(new Blob([data], { type }));
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

export function paged(items, render) {
  const box = node("div");
  function show(start) {
    box.replaceChildren(render(items.slice(start, start + 20)));
    if (items.length > 20) {
      const nav = row();
      if (start) nav.append(button("Back", () => show(start - 20)));
      nav.append(
        node("small", start + 1 + "–" + Math.min(start + 20, items.length) + " / " + items.length),
      );
      if (start + 20 < items.length) nav.append(button("Next", () => show(start + 20)));
      box.append(nav);
    }
  }
  show(0);
  return box;
}
