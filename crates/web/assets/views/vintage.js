import { catalogue, command, settings } from "../api.js";
import { button, choose, input, joined, node, page, row, wrap } from "../dom.js";
import { locale, t } from "../locale.js";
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
  let machines = [];
  const search = input(t("search")),
    list = node("div", "", "grid");
  const { label, select } = choose(
    t("vintage"),
    [
      ["installed", t("installed")],
      ["favourites", t("favourites")],
      ["all", t("all")],
    ],
    "installed",
    render,
  );

  /** @param {Program} machine */
  function card({ id, name, maker, year, elo, author, installed }) {
    const star = button(favourites.includes(id) ? "★" : "☆", async () => {
      await command({ toggleFavourite: { program: id } });
      ({ favourites } = await settings());
      render();
    });
    const link = node("a", name);
    link.href = `https://jromang.github.io/femtochess/vintage/?lang=${locale}#${encodeURIComponent(id)}`;
    link.target = "_blank";
    link.rel = "noreferrer";
    const play = installed ? [button(t("play"), () => setup({ machine: id }), "")] : [];
    return wrap(
      "article",
      "",
      node("small", joined(maker, year, elo && `${elo} Elo`)),
      wrap("h3", "", link),
      node("p", author),
      row(star, ...play),
    );
  }
  function render() {
    const words = search.value.toLowerCase();
    const found = machines.filter(
      (m) =>
        (select.value === "all" ||
          (select.value === "installed" ? m.installed : favourites.includes(m.id))) &&
        Object.values(m).join(" ").toLowerCase().includes(words),
    );
    list.replaceChildren(...found.map(card));
  }
  function playAny() {
    const installed = machines.filter((m) => m.installed);
    if (!installed.length) return;
    return setup({ machine: installed[Math.floor(Math.random() * installed.length)].id });
  }
  search.oninput = render;
  const random = button(t("random"), playAny);
  random.disabled = true;
  pending.before(row(search, label, button(t("import"), romImporter, ""), random));
  pending.after(list);
  machines = await catalogue();
  if (!pending.isConnected) return;
  random.disabled = false;
  render();
}
