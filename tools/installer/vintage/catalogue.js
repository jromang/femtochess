const $ = id => document.getElementById(id);
const dialog = document.querySelector("dialog");
let language;
try { language = localStorage.getItem("femtochess.language"); } catch { /* Optional preference */ }
const lang = (new URLSearchParams(location.search).get("lang") || language || navigator.language)
  .startsWith("fr") ? "fr" : "en";
const t = (fr, en) => lang === "fr" ? fr : en;
document.documentElement.lang = lang;
$("language").value = lang;
$("language").onchange = () => {
  const url = new URL(location.href);
  url.searchParams.set("lang", $("language").value);
  location.href = url.href;
};
if (lang === "fr") {
  document.title = "Collection vintage · FemtoChess";
  for (const n of document.querySelectorAll("[data-fr]")) n.textContent = n.dataset.fr;
}
$("query").placeholder = t("Machine, auteur, ROM, SHA-256…", "Machine, author, ROM, SHA-256…");

const esc = value => String(value).replaceAll("&", "&amp;").replaceAll("<", "&lt;")
  .replaceAll(">", "&gt;").replaceAll('"', "&quot;");
const fold = text => text.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
const join = values => values.filter(Boolean).join(" · ");
const rate = x => x ? x.toFixed(2).replace(".", t(",", ".")) + "×" : "—";
const slow = p => p.speed.length ? Math.min(...p.speed) : null;
const fast = p => p.speed.length ? Math.max(...p.speed) : null;
const decade = p => Math.floor(p.year / 10) * 10;
const builtin = t("Intégré", "Built in");
const compare = t("Comparer", "Compare");
const selectedLabel = t("Cochez 2 à 4 machines à comparer.", "Select 2–4 machines to compare.");
const authors = t("Programmeur", "Programmer");
const year = t("Année", "Year");
const source = "https://github.com/jromang/femtochess";
const limit = 4;
const selected = new Set();
const expanded = new Set();
let data, index, families, search, photoIds, feature;
let view = "list", sort = "name", direction = 1;

function setup(catalogue) {
  data = catalogue;
  const {profiles, files, photos, version} = data;
  index = new Map(profiles.map(p => [p.id, p]));
  families = new Map();
  search = new Map();
  for (const p of profiles) {
    if (!families.has(p.family)) families.set(p.family, []);
    families.get(p.family).push(p);
    const keys = [p.archive, ...p.modules].filter(Boolean);
    const chips = keys.flatMap(k => files[k].map(f => [f.file, f.crc32, f.sha256].join(" ")));
    search.set(p.id, fold([p.id, p.name, p.author, p.maker, p.year, p.about[lang],
      ...keys.map(k => k + ".zip"), ...chips].join(" ")));
  }
  for (const group of families.values()) group.sort((a,b) => a.year - b.year || a.name.localeCompare(b.name));
  const distinct = get => [...new Set(profiles.map(get).filter(Boolean))].sort();
  for (const maker of distinct(p => p.maker)) $("maker").add(new Option(maker));
  for (const d of distinct(decade)) $("decade").add(new Option(d + "–" + (d + 9), d));
  const years = distinct(p => p.year);
  $("period").textContent = t("Échecs électroniques", "Computer chess") + " / " + years[0] + " — " + years.at(-1);
  $("version").textContent = "FemtoChess " + version;
  $("totals").textContent = join([families.size + t(" familles"," families"), profiles.length +
    t(" programmes"," programs"), Object.keys(files).length + t(" jeux de ROMs"," ROM sets")]);
  photoIds = ["vcc", ...Object.keys(photos).filter(k => k !== "vcc")];
  showcase(0);
  $("filters").onsubmit = e => e.preventDefault();
  $("filters").oninput = render;
  $("illustrated").onchange = render;
  $("filters").onreset = () => {
    $("illustrated").checked = false;
    expanded.clear();
    setTimeout(render, 0);
  };
  for (const mode of ["list","timeline"]) $(mode).onclick = () => {
    view = mode;
    for (const v of ["list","timeline"]) $(v).setAttribute("aria-pressed", v === view);
    render();
  };
  $("info").onclick = () => show(t("Lire les données", "Reading the data"), methodology());
  $("compare").onclick = comparison;
  $("compare").title = selectedLabel;
  $("floating").onclick = comparison;
  new IntersectionObserver(([entry]) => {
    $("floating").hidden = entry.isIntersecting;
  }).observe($("compare"));
  $("close").onclick = () => dialog.close();
  dialog.onclose = () => {
    if (location.hash) history.replaceState(null, "", location.pathname + location.search);
  };
  window.onhashchange = route;
  document.addEventListener("click", actions);
  document.addEventListener("change", e => {
    if (e.target.dataset.pick) toggle(e.target.dataset.pick);
    if (e.target.id === "variants") openProfile(e.target.value);
  });
  render();
  route();
}

function picture(p, featured = false) {
  const photo = data.photos[p.id];
  if (!photo) return "";
  const license = photo.license.replace("/", " ").toUpperCase();
  return `<figure>
    <a href="${featured ? "#" + p.id : esc(photo.url)}" rel="noreferrer"><img referrerpolicy="no-referrer" alt="${esc(p.name)}" src="${esc(photo.url)}"></a>
    ${featured ? `<div class="caption"><a href="#${p.id}">${esc(p.maker)} · ${esc(p.name)} · ${p.year} ↗</a></div>` : ""}
    <figcaption class="credit">${esc(photo.author)} /
      <a href="https://creativecommons.org/licenses/${photo.license}/">CC ${license}</a> (via Wikimedia Commons)
    </figcaption></figure>`;
}
function showcase(n) {
  if (!photoIds.length) return;
  const box = $("showcase");
  feature = (n + photoIds.length) % photoIds.length;
  box.innerHTML = picture(index.get(photoIds[feature]), true) +
    `<div id="arrows"><button data-step="-1" aria-label="${t("Photo précédente","Previous photo")}">←</button>
     <button data-step="1" aria-label="${t("Photo suivante","Next photo")}">→</button></div>`;
}
document.addEventListener("error", event => {
  const img = event.target;
  if (img.tagName !== "IMG" || !img.closest("figure")) return;
  if (img.closest("#showcase")) {
    photoIds.splice(feature, 1);
    if (photoIds.length) showcase(feature);
    else $("showcase").hidden = true;
  } else img.closest("figure").remove();
}, true);

function matches(p, words) {
  const lo = $("low").value, hi = $("high").value;
  return (!$("maker").value || p.maker === $("maker").value)
    && (!$("decade").value || decade(p) === Number($("decade").value))
    && (!lo || (p.elo && p.elo >= Number(lo))) && (!hi || (p.elo && p.elo <= Number(hi)))
    && (!$("illustrated").checked || data.photos[p.id])
    && words.every(w => search.get(p.id).includes(w));
}
function order(a,b) {
  const value = p => sort === "speed" ? slow(p) : sort === "peak" ? fast(p) : p[sort];
  const x = value(a), y = value(b);
  if (!x || !y) return Number(!x) - Number(!y);
  return direction * (typeof x === "number" ? x-y : x.localeCompare(y, lang, {numeric:true}));
}
function pick(p) {
  return `<input type="checkbox" data-pick="${p.id}" aria-label="${compare} · ${esc(p.name)}" ${selected.has(p.id) ? "checked" : ""}>`;
}
function title(p) {
  return `<a href="#${p.id}">${esc(p.name)}</a>`;
}
function row(p, group) {
  const more = group && group.length > 1;
  const label = more ? `<button data-group="${p.family}" aria-expanded="${expanded.has(p.family)}">${group.length} versions ${expanded.has(p.family) ? "−" : "+"}</button>` : "";
  return `<tr class="${group ? "" : "child"}">
    <td class="pick">${pick(p)}</td>
    <td class="machine">${title(p)} ${label}<small>${esc(p.maker || builtin)}</small></td>
    <td>${p.year}</td><td class="author">${esc(p.author || "—")}</td>
    <td class="num">${p.elo ?? "—"}</td><td class="num speed">${rate(slow(p))}</td>
    <td class="num peak">${rate(fast(p))}</td>
    <td class="archive"><code>${esc(p.archive || builtin)}</code></td></tr>`;
}
function table(groups) {
  const headers = [["name","Machine","machine"],["year",year,""],["author",authors,"author"],
    ["elo","Elo","num"],["speed","P4 ×","num"],["peak","Max. ×","num peak"],["archive","ROM","archive"]];
  const head = headers.map(([key,label,css]) => `<th class="${css}" aria-sort="${key !== sort ? "none" : direction === 1 ? "ascending" : "descending"}"><button data-sort="${key}">${label}${key === sort ? direction === 1 ? " ↑" : " ↓" : ""}</button></th>`);
  const rows = groups.map(group => {
    const first = sort === "name" ? group.find(p => p.id === p.family) || group[0] : [...group].sort(order)[0];
    return {first, group};
  }).sort((a,b) => order(a.first,b.first));
  const body = rows.map(({first,group}) => row(first, group) + (expanded.has(first.family) ?
    group.filter(p => p !== first).map(p => row(p)).join("") : ""));
  return `<table><thead><tr><th class="pick" title="${selectedLabel}" aria-label="${compare}">☑</th>${head.join("")}</tr></thead><tbody>${body.join("")}</tbody></table>`;
}
function timeline(profiles) {
  const years = new Map();
  for (const p of profiles.sort((a,b) => a.year-b.year || a.name.localeCompare(b.name))) {
    if (!years.has(p.year)) years.set(p.year, []);
    years.get(p.year).push(p);
  }
  return [...years].map(([y, list]) => `<section class="era"><h2 class="year">${y}</h2><div>
    ${list.map(p => `<div class="entry">${pick(p)}<p>${title(p)}<small>${esc(join([p.maker,p.author]))}</small></p>
    <span>${p.elo ? p.elo+" Elo" : "—"}</span></div>`).join("")}</div></section>`).join("");
}
function render() {
  const words = fold($("query").value.trim()).split(/\s+/);
  const groups = [...families.values()].map(g => g.filter(p => matches(p,words))).filter(g => g.length);
  const profiles = groups.flat();
  $("count").textContent = groups.length + t(" familles · "," families · ") + profiles.length +
    t(" programmes"," programs");
  $("results").innerHTML = !profiles.length ? `<p>${t("Aucun résultat. Essayez des critères plus larges.", "No results. Try broader filters.")}</p>`
    : view === "list" ? table(groups) : timeline(profiles);
  syncSelection();
}
function syncSelection() {
  for (const input of document.querySelectorAll("[data-pick]")) {
    input.checked = selected.has(input.dataset.pick);
    input.disabled = !input.checked && selected.size === limit;
  }
  $("compare").disabled = selected.size < 2;
  $("compare").textContent = compare + (selected.size ? " (" + selected.size + ")" : "");
  $("floating").disabled = selected.size < 2;
  $("floating").textContent = $("compare").textContent;
  $("basket").hidden = !selected.size;
  $("basket").innerHTML = [...selected].map(id =>
    `<button data-remove="${id}">${esc(index.get(id).name)} ×</button>`).join("") +
    (selected.size < 2 ? t("Cochez une autre machine.", "Select another machine.") : "");
}
function toggle(id) {
  if (selected.has(id)) selected.delete(id);
  else if (selected.size < limit) selected.add(id);
  syncSelection();
}

function methodology() {
  return `<p>${t("Les Elo sont des estimations issues du catalogue de Randy pour PicoChess. Un tiret indique une valeur inconnue. Les filtres Elo excluent ces valeurs.", "Elo estimates come from Randy’s PicoChess catalogue. A dash means unknown. Elo bounds exclude unrated machines.")}
    <a href="https://github.com/RandyR99/mame_for_picochess">PicoChess ↗</a></p>
    <p>${t("La colonne P4 indique la plus basse des deux vitesses de recherche mesurées après 1.Ca3 et 1.g4. La valeur maximale correspond à la plus rapide des deux recherches. À 2×, la machine émule deux secondes en une seconde réelle.", "P4 shows the lower of two search speeds after 1.Na3 and 1.g4. The maximum is the faster of these two searches. At 2×, two seconds are emulated in one second of wall time.")}</p>
    <p>${t("Mesures sur CoreP4X à 400 MHz, mode rapide, sur plusieurs versions de test et tailles de cache. Chaque coup ouvre une nouvelle partie. On retient la médiane des essais répétés. Une réponse du livre d’ouvertures peut gonfler la vitesse. Ces deux mesures ne prédisent pas la vitesse sur une partie entière.", "CoreP4X at 400 MHz in Fast mode, across several test builds and cache sizes. Each move starts a fresh game. Repeated trials use the median. Book moves can inflate speeds. These two samples cannot predict speed over an entire game.")}</p>
    <p><a href="${source}/tree/main/tools/vintage/rv32/corep4x">${t("Mesures brutes","Raw measurements")}</a> ·
    <a href="${source}/tree/${data.version}/crates/retro/src">${t("Documentation des machines","Machine documentation")}</a></p>`;
}

function show(heading, html) {
  $("heading").textContent = heading;
  $("panel").innerHTML = html;
  if (!dialog.open) dialog.showModal();
  dialog.scrollTop = 0;
  syncSelection();
}
function archive(key, open = false) {
  const files = data.files[key].map(f => `<div class="file">
    <strong>${esc(f.file)}</strong> · ${f.size.toLocaleString(lang)} ${t("octets", "bytes")} · CRC32 ${f.crc32}
    <code>${f.sha256}</code>
    <button data-copy="${f.sha256}">${t("Copier le SHA-256", "Copy SHA-256")}</button></div>`);
  return `<details ${open ? "open" : ""}><summary>${esc(key)}.zip · ${files.length} ${t("fichier(s)","file(s)")}</summary>${files.join("")}</details>`;
}
function story(p) {
  return (data.history[p.id] || data.history[p.family])?.[lang] || p.about[lang];
}
const sampleA = t("1.Ca3","1.Na3");
const maximum = t("Max. observé","Observed max");
function profile(p) {
  const variants = families.get(p.family);
  const opts = variants.map(v => `<option value="${v.id}" ${v===p ? "selected" : ""}>${esc(v.name)} · ${v.year} (${v.id})</option>`);
  const version = opts.length === 1 ? "" :
    `<select id="variants" aria-label="Version">${opts.join("")}</select>`;
  const facts = [[year,p.year],["Elo",p.elo || "—"],[sampleA,rate(p.speed[0])],
    ["1.g4",rate(p.speed[1])],[maximum,rate(fast(p))]];
  const roms = p.archive ? `<h3>${t("ROM requise","Required ROM")} · ${esc(p.archive)}.zip</h3>
    <p class="rights">${esc($("rights").textContent)}</p>
    <p>${t("Chaque empreinte correspond à un fichier extrait du ZIP.", "Each hash identifies one file inside the ZIP.")}</p>
    ${archive(p.archive,true)}
    ${p.modules.length ? `<h3>${t("Cartouches facultatives","Optional cartridges")}</h3>${p.modules.map(k => archive(k)).join("")}` : ""}
    <p><a href="../#vintage">${t("Préparer la carte SD","Prepare the SD card")} ↗</a></p>`
    : `<p>${t("Programme intégré. Aucune ROM à fournir.", "Built-in program. No ROM required.")}</p>`;
  show(join([p.maker || builtin,p.id]), `<h2>${esc(p.name)}</h2>
    ${picture(p)}
    <p><strong>${esc(p.about[lang])}</strong></p><p>${esc(story(p))}</p>
    ${p.id === "microchess" ? '<a href="https://www.computerhistory.org/chess/early-microcomputer-chess/">Computer History Museum ↗</a>' : ""}
    <div class="tray">${version}<label>${pick(p)} ${compare}</label>
    <button data-share>${t("Copier le lien","Copy link")}</button></div>
    <dl>${facts.map(([k,v]) => `<div><dt>${k}</dt><dd>${v}</dd></div>`).join("")}</dl>
    <details><summary>${t("Elo et vitesses CoreP4X", "Elo and CoreP4X speeds")}</summary>${methodology()}</details>
    ${roms}`);
}
function comparison() {
  const group = [...selected].map(k => index.get(k));
  const fields = [["Machine",p => title(p)], [t("Marque","Maker"),p => esc(p.maker || builtin)],
    [year,p => p.year], [authors,p => esc(p.author || "—")],["Elo",p => p.elo ?? "—"],
    [sampleA,p => rate(p.speed[0])],["1.g4",p => rate(p.speed[1])],[maximum,p => rate(fast(p))],
    ["ROM",p => p.archive ? esc(p.archive)+".zip" : builtin],
    [t("Modules","Cartridges"),p => esc(p.modules.join(", ") || "—")],
    [t("Histoire","History"),p => esc(story(p))]];
  show(compare, `<div class="compare"><table style="--width:${group.length*142+84}px"><tbody>
    ${fields.map(([name,cell]) => `<tr><th scope="row">${name}</th>${group.map(p => `<td>${cell(p)}</td>`).join("")}</tr>`).join("")}
    </tbody></table></div><details><summary>${t("Elo et vitesse","Elo and speed")}</summary>${methodology()}</details>`);
}
function route() {
  const p = index.get(location.hash.slice(1));
  if (p) profile(p);
  else if (dialog.open) dialog.close();
}
function openProfile(id) {
  history.replaceState(null, "", "#" + id);
  route();
}
async function actions(e) {
  const button = e.target.closest("button");
  if (!button) return;
  const d = button.dataset;
  if (d.group) {
    if (expanded.has(d.group)) expanded.delete(d.group);
    else expanded.add(d.group);
    render();
    document.querySelector(`[data-group="${d.group}"]`).focus({preventScroll:true});
  }
  if (d.sort) {
    direction = sort === d.sort ? -direction : 1;
    sort = d.sort;
    render();
    document.querySelector(`[data-sort="${sort}"]`).focus({preventScroll:true});
  }
  if (d.step) {
    showcase(feature + Number(d.step));
    document.querySelector(`[data-step="${d.step}"]`).focus({preventScroll:true});
  }
  if (d.remove) toggle(d.remove);
  if (d.copy || "share" in d) {
    const text = d.copy || location.href;
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = t("Copié ✓","Copied ✓");
    } catch { window.prompt(t("Copier","Copy"),text); }
  }
}

try {
  const response = await fetch("catalogue.json");
  if (!response.ok) throw new Error(response.statusText);
  setup(await response.json());
} catch (error) {
  $("count").textContent = t("Catalogue indisponible. Rechargez la page.", "Catalogue unavailable. Reload the page.");
  console.error(error);
}
