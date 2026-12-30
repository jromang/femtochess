import { explain } from "./errors.js";
import { t } from "./locale.js";

/**
 * The elements that index.html gives an id.
 * @typedef {{
 *   board: HTMLDivElement,
 *   bottomSide: HTMLDivElement,
 *   close: HTMLButtonElement,
 *   code: HTMLInputElement,
 *   connect: HTMLButtonElement,
 *   instructions: HTMLParagraphElement,
 *   modal: HTMLDialogElement,
 *   nav: HTMLElement,
 *   notice: HTMLDivElement,
 *   page: HTMLDivElement,
 *   pair: HTMLFormElement,
 *   panel: HTMLDivElement,
 *   scoresheet: HTMLDivElement,
 *   sheet: HTMLDivElement,
 *   status: HTMLSpanElement,
 *   table: HTMLDivElement,
 *   topSide: HTMLDivElement,
 *   workspace: HTMLDivElement,
 * }} Ids
 */

/**
 * @template {keyof Ids} K
 * @param {K} id
 */
export const $ = (id) => /** @type {Ids[K]} */ (document.getElementById(id));

export const panel = $("panel"),
  page = $("page"),
  sheet = $("sheet"),
  board = $("board");

/**
 * An element with this text, never markup.
 * @template {keyof HTMLElementTagNameMap} K
 * @param {K} tag
 * @param {string | number | null} [text]
 * @param {string} [cls]
 */
export const node = (tag, text = "", cls = "") => {
  const el = document.createElement(tag);
  el.className = cls;
  el.textContent = String(text ?? "");
  return el;
};

/**
 * @template {keyof HTMLElementTagNameMap} K
 * @param {K} tag
 * @param {string} cls
 * @param {(Node | string)[]} kids
 */
export const wrap = (tag, cls, ...kids) => {
  const el = node(tag, "", cls);
  el.append(...kids);
  return el;
};

/** @param {(Node | string)[]} kids */
export const row = (...kids) => wrap("div", "row", ...kids);

/**
 * @param {string} text
 * @param {() => unknown} action
 * @param {string} [cls]
 */
export function button(text, action, cls = "quiet") {
  const el = node("button", text, cls);
  el.type = "button";
  el.onclick = () => run(action);
  return el;
}

/**
 * @param {string} symbol
 * @param {string} label
 * @param {() => unknown} action
 * @param {string} [cls]
 */
export function iconButton(symbol, label, action, cls) {
  const control = button(symbol, action, cls);
  control.setAttribute("aria-label", label);
  control.title = label;
  return control;
}

/** @param {string} text */
export const title = (text) => node("h2", text);

/** The look of a button that is one of several: the one in force stands out. @param {boolean} on */
export const quiet = (on) => (on ? "quiet active" : "quiet");

/**
 * @param {string} [placeholder]
 * @param {string | number} [value]
 */
export const input = (placeholder = "", value = "") => {
  const el = node("input");
  el.placeholder = placeholder;
  el.value = String(value);
  el.setAttribute("aria-label", placeholder);
  return el;
};

/**
 * @param {string} text
 * @param {string} [value]
 */
export function checkbox(text, value) {
  const el = input(text, value);
  el.type = "checkbox";
  return el;
}

/**
 * A list under a label. An entry is a value, then the text the player reads.
 * @param {string} text
 * @param {(readonly [string | number, string])[]} entries
 * @param {string | number | null | undefined} value
 * @param {(value: string) => unknown} [change]
 */
export function choose(text, entries, value, change) {
  const select = node("select");
  for (const [id, name] of entries)
    select.add(new Option(name, String(id), false, String(value) === String(id)));
  if (change) select.onchange = () => run(() => change(select.value));
  return { label: wrap("label", "", text, select), select };
}

/** @type {ReturnType<typeof setTimeout> | undefined} */
let timer;

/** @param {string} text */
export function notice(text) {
  clearTimeout(timer);
  $("notice").hidden = false;
  $("notice").textContent = text;
  timer = setTimeout(() => {
    $("notice").hidden = true;
  }, 3800);
}

/**
 * Says what went wrong, and keeps the cause where a developer looks for it.
 * @param {unknown} error
 */
export function report(error) {
  const id = explain(error);
  if (!id) return;
  console.warn(error);
  notice(t(id));
}

/** @param {() => unknown} action */
export async function run(action) {
  try {
    await action();
  } catch (error) {
    $("modal").close();
    report(error);
  }
}

/** @param {(Node | string)[]} kids */
export function modal(...kids) {
  sheet.replaceChildren(...kids);
  const heading = sheet.querySelector("h2");
  if (heading) heading.id = "sheet-title";
  $("modal").showModal();
}

/** @param {() => void} action */
export const onceClosed = (action) => $("modal").addEventListener("close", action, { once: true });

/**
 * @param {string} name
 * @param {BlobPart} data
 * @param {string} [type]
 */
export function download(name, data, type = "application/x-chess-pgn") {
  const link = node("a");
  link.download = name;
  link.href = URL.createObjectURL(new Blob([data], { type }));
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

/**
 * A long list, twenty at a time.
 * @template T
 * @param {T[]} items
 * @param {(items: T[]) => Node} render
 */
export function paged(items, render) {
  const box = node("div");
  /** @param {number} start */
  function show(start) {
    box.replaceChildren(render(items.slice(start, start + 20)));
    if (items.length <= 20) return;
    const end = Math.min(start + 20, items.length);
    const nav = row();
    if (start) nav.append(button(t("back"), () => show(start - 20)));
    nav.append(node("small", `${start + 1}–${end} / ${items.length}`));
    if (end < items.length) nav.append(button(t("next"), () => show(end)));
    box.append(nav);
  }
  show(0);
  return box;
}

/**
 * A table with its headings, and the body to fill.
 * @param {string[]} headings
 */
export function comparisonTable(headings) {
  const table = node("table", "", "comparison");
  table
    .createTHead()
    .insertRow()
    .append(...headings.map((text) => node("th", text)));
  return { table, body: table.createTBody() };
}

/** The parts that there are, on one line. */
export const joined = (/** @type {(string | number | null | undefined | false)[]} */ ...parts) =>
  parts.filter(Boolean).join(" · ");
