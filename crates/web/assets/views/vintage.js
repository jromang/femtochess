import { act, api, catalogue, knownRoms } from "../api.js";
import { $, button, choose, input, modal, node, page, row, run, title, wrap } from "../dom.js";
import { Refusal } from "../errors.js";
import { locale, t } from "../locale.js";
import { navigate } from "../router.js";
import { store } from "../store.js";
import { setup } from "./setup.js";

export async function vintage() {
  const p = await api("settings");
  const search = input(t("search")),
    list = node("div", "", "grid");
  const subset = choose(
    t("vintage"),
    [
      ["installed", t("installed")],
      ["favorites", t("favourites")],
      ["all", t("all")],
    ],
    "installed",
    () => render(),
  );
  let machines = [];
  function render() {
    const mode = subset.lastChild.value;
    const found = machines.filter(
      (m) =>
        (mode === "all" || (mode === "installed" ? m.installed : p.favorites.includes(m.id))) &&
        Object.values(m).join(" ").toLowerCase().includes(search.value.toLowerCase()),
    );
    list.replaceChildren(
      ...found.map((m) => {
        const star = button(p.favorites.includes(m.id) ? "★" : "☆", async () => {
          await act("favorite", m.index);
          p.favorites = (await api("settings")).favorites;
          render();
        });
        const link = node("a", m.name);
        link.href =
          "https://jromang.github.io/femtochess/vintage/?lang=" +
          locale +
          "#" +
          encodeURIComponent(m.id);
        link.target = "_blank";
        link.rel = "noreferrer";
        const controls = row(star);
        if (m.installed) controls.append(button(t("play"), () => setup(m.id), ""));
        return wrap(
          "article",
          "",
          node("small", [m.maker, m.year, m.elo ? m.elo + " Elo" : ""].filter(Boolean).join(" · ")),
          wrap("h3", "", link),
          node("p", m.author),
          controls,
        );
      }),
    );
  }
  search.oninput = render;
  page.append(
    row(
      search,
      subset,
      button(t("import"), romImporter, ""),
      button(t("random"), () => {
        const list = machines.filter((m) => m.installed);
        if (list.length) return setup(list[Math.floor(Math.random() * list.length)].id);
      }),
    ),
    list,
  );
  machines = await catalogue();
  render();
}

async function romImporter() {
  const { scanFiles } = await import("../roms.js");
  const { sha256 } = await import("../hash.min.js");
  const digest = async (bytes) =>
    Array.from(sha256(bytes), (b) => b.toString(16).padStart(2, "0")).join("");
  const file = input("ROM / ZIP");
  file.type = "file";
  file.multiple = true;
  const folder = input("ROM");
  folder.type = "file";
  folder.webkitdirectory = true;
  const url = input("https://… · ipfs://…");
  const link = node("a", "HTTPS · IPFS · WebTorrent ↗");
  link.href = "https://jromang.github.io/femtochess/#rom-link";
  link.target = "_blank";
  link.rel = "noreferrer";
  const progress = node("p"),
    results = node("div");
  const controller = new AbortController();
  $("modal").addEventListener("close", () => controller.abort(), {
    once: true,
  });
  async function scan() {
    progress.textContent = "…";
    const roms = await knownRoms(controller.signal);
    const files = [...file.files, ...folder.files];
    if (url.value) {
      const { downloadSource, sourceKind } = await import("../sources.js");
      let source = url.value.trim();
      if (sourceKind(source) === "ipfs") {
        const path = source.replace(/^(ipfs:\/\/|\/ipfs\/)/i, "");
        if (
          !/^(Qm[1-9A-HJ-NP-Za-km-z]{44}|b[a-z2-7]{20,})(\/[^?#\\]*)?$/.test(path) ||
          path.includes("..")
        )
          throw new Refusal("rom-link-invalid");
        if (!confirm(t("share-cid"))) return;
        source = "https://gateway.pinata.cloud/ipfs/" + path;
      }
      if (!URL.canParse(source) || new URL(source).protocol !== "https:")
        throw new Refusal("rom-link-invalid");
      const blob = await downloadSource(source, {
        signal: controller.signal,
        onProgress: (i) => (progress.textContent = Math.floor(i / 1024) + " KiB"),
      }).catch((cause) => {
        throw controller.signal.aborted ? cause : new Refusal("download-failed", { cause });
      });
      files.push(new File([blob], "download.zip"));
    }
    const found = await scanFiles(
      files,
      roms,
      (i, total) => (progress.textContent = i + " / " + total),
      digest,
    );
    const chips = new Map(found.map((f) => [f.rom.sha256, f.bytes]));
    const sets = new Set(roms.filter((r) => chips.has(r.sha256)).map((r) => r.set));
    results.replaceChildren();
    progress.textContent = chips.size + " ROMs";
    const installed = new Set((await catalogue()).filter((m) => m.installed).map((m) => m.archive));
    const installs = [];
    for (const name of sets) {
      const members = roms.filter((r) => r.set === name);
      const parts = members.map((r) => chips.get(r.sha256)).filter(Boolean);
      const label = row(
        node("span", members[0].name + " · " + parts.length + "/" + members.length),
      );
      if (installed.has(name)) label.append(node("small", t("installed")));
      else if (parts.length === members.length) {
        const install = async () => {
          await api("rom", new Blob(parts), { "X-Name": name });
          store.collection = null;
          control.disabled = true;
          control.textContent = "✓";
        };
        const control = button(t("import"), install);
        label.append(control);
        installs.push({ install, control });
      }
      results.append(label);
    }
    if (installs.length > 1)
      results.prepend(
        button(t("all"), async () => {
          for (const [i, item] of installs.entries()) {
            if (controller.signal.aborted) break;
            progress.textContent = i + 1 + " / " + installs.length;
            if (!item.control.disabled) await item.install();
          }
        }),
      );
  }
  modal(
    title(t("vintage")),
    file,
    folder,
    url,
    row(button(t("search"), scan, ""), link),
    node("p", t("rom-link-help")),
    progress,
    results,
  );
  $("modal").addEventListener(
    "close",
    () => {
      if (store.tab === "Vintage" && !store.collection) run(() => navigate("Vintage"));
    },
    { once: true },
  );
}
