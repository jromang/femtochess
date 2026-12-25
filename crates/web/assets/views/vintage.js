import { act, catalogue, settings } from "../api.js";
import { button, choose, input, joined, node, page, row, wrap } from "../dom.js";
import { locale, t } from "../locale.js";
import { romImporter } from "./roms.js";
import { setup } from "./setup.js";

/** @import { Program } from "../api-types.d.ts" */

/** The vintage chess computers, and the ROMs to add. */
export async function vintage() {
  let { favorites } = await settings();
  /** @type {Program[]} */
  let machines = [];
  const search = input(t("search")),
    list = node("div", "", "grid");
  const { label, select } = choose(
    t("vintage"),
    [
      ["installed", t("installed")],
      ["favorites", t("favourites")],
      ["all", t("all")],
    ],
    "installed",
    render,
  );

  /** @param {Program} machine */
  function card({ index, id, name, maker, year, elo, author, installed }) {
    const star = button(favorites.includes(id) ? "★" : "☆", async () => {
      await act("favorite", index);
      ({ favorites } = await settings());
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
          (select.value === "installed" ? m.installed : favorites.includes(m.id))) &&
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
  page.append(
    row(search, label, button(t("import"), romImporter, ""), button(t("random"), playAny)),
    list,
  );
  machines = await catalogue();
  render();
}
