import { cataloguePages, command, playable, settings } from "../api.js";
import { button, choose, input, joined, node, page, row, wrap } from "../dom.js";
import { pair } from "../duel.js";
import { locale, t } from "../locale.js";
import { tournament } from "./duel.js";
import { romImporter } from "./roms.js";
import { setup } from "./setup.js";

/** @import { Program } from "../api-types.d.ts" */

/** The vintage chess computers, and the ROMs to add. */
export async function vintage() {
  const pending = node("p", t("loading-programs"), "muted");
  pending.setAttribute("role", "status");
  page.append(pending);
  try {
    await collection(pending);
  } finally {
    pending.remove();
  }
}

/** @param {HTMLElement} pending */
async function collection(pending) {
  let { favourites } = await settings();
  if (!pending.isConnected) return;
  /** @type {Program[]} */
  const machines = [];
  let complete = false;
  const search = input(t("search")),
    list = node("div", "", "grid");
  const states = {
    builtIn: t("rom-builtin"),
    complete: t("rom-complete"),
    incomplete: t("rom-incomplete"),
    missing: t("rom-missing"),
  };
  const cpu = choose(t("processor"), [["all", t("all")]], "all", render);
  const { label, select } = choose(
    t("vintage"),
    [
      ["installed", t("installed")],
      ["favourites", t("favourites")],
      ...Object.entries(states),
      ["all", t("all")],
    ],
    "installed",
    render,
  );

  /** @param {Program} machine */
  function card(machine) {
    const { id, name, maker, year, elo, author, processor, availability } = machine;
    const star = button(favourites.includes(id) ? "★" : "☆", async () => {
      await command({ toggleFavourite: { program: id } });
      ({ favourites } = await settings());
      render();
    });
    const link = node("a", name);
    link.href = `https://jromang.github.io/femtochess/vintage/?lang=${locale}#${encodeURIComponent(id)}`;
    link.target = "_blank";
    link.rel = "noreferrer";
    const play = playable(machine) ? [button(t("play"), () => setup({ machine: id }), "")] : [];
    return wrap(
      "article",
      "",
      node("small", joined(maker, year, elo && `${elo} Elo`)),
      wrap("h3", "", link),
      node("p", joined(author, processor)),
      node("small", states[availability]),
      row(star, ...play),
    );
  }
  /** @param {Program[]} [items] */
  function filtered(items = machines) {
    const words = search.value.toLowerCase();
    return items.filter(
      (m) =>
        (cpu.select.value === "all" || m.processor === cpu.select.value) &&
        (select.value === "all" ||
          (select.value === "installed" && playable(m)) ||
          (select.value === "favourites" && favourites.includes(m.id)) ||
          select.value === m.availability) &&
        Object.values(m).join(" ").toLowerCase().includes(words),
    );
  }
  function render() {
    const found = filtered();
    random.disabled = !complete || !found.some(playable);
    list.replaceChildren(...found.map(card));
  }
  function playAny() {
    const installed = filtered().filter(playable);
    if (!installed.length) return;
    return setup({ machine: installed[Math.floor(Math.random() * installed.length)].id });
  }
  search.oninput = render;
  const random = button(t("random"), playAny);
  random.disabled = true;
  pending.before(row(search, label, cpu.label, button(t("import"), romImporter, ""), random));
  pending.after(list);
  const duel = button(t("duel"), () => tournament(machines));
  for await (const batch of cataloguePages()) {
    if (!pending.isConnected) return;
    machines.push(...batch);
    list.append(...filtered(batch).map(card));
    if (
      !duel.isConnected &&
      pair.every((id) => machines.some((m) => m.id === id && m.availability === "builtIn"))
    )
      pending.before(duel);
  }
  complete = true;
  const processors = new Set(machines.flatMap((m) => (m.processor ? [m.processor] : [])));
  for (const name of [...processors].sort()) cpu.select.add(new Option(name, name));
  random.disabled = !filtered().some(playable);
}
