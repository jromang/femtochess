import translations from "./messages.js";

const $ = id => document.getElementById(id);
const dialog = document.querySelector("dialog");
const languageKey = "femtochess.language";
let saved;
try { saved = localStorage.getItem(languageKey); } catch { /* Optional preference */ }
const requested = new URLSearchParams(location.search).get("lang");
const lang = [requested, saved, ...(navigator.languages || [navigator.language])]
  .map(tag => tag?.split("-")[0].toLowerCase())
  .find(code => Object.hasOwn(translations.languages, code)) || "en";
const ui = translations.messages[lang];
document.documentElement.lang = lang;
document.title = ui.title + " · FemtoChess";
document.querySelector('meta[name="description"]').content = ui.description;
for (const node of document.querySelectorAll("[data-text]")) node.textContent = ui[node.dataset.text];
for (const [code, name] of Object.entries(translations.languages)) {
  const option = new Option(name, code);
  option.lang = code;
  $("language").add(option);
}
$("language").value = lang;
$("language").setAttribute("aria-label", ui.language);
$("language").onchange = () => {
  const code = $("language").value;
  try { localStorage.setItem(languageKey, code); } catch { /* The URL still selects the language. */ }
  const url = new URL(location.href);
  url.searchParams.set("lang", code);
  location.href = url.href;
};
$("query").placeholder = ui.placeholder;

const esc = value => String(value).replaceAll("&", "&amp;").replaceAll("<", "&lt;")
  .replaceAll(">", "&gt;").replaceAll('"', "&quot;");
const fold = text => text.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
const join = values => values.filter(Boolean).join(" · ");
const speedFormat = new Intl.NumberFormat(lang, {minimumFractionDigits: 3, maximumFractionDigits: 3});
const timeFormat = new Intl.NumberFormat(lang, {minimumFractionDigits: 2, maximumFractionDigits: 2});
const rate = x => x ? speedFormat.format(x) + "×" : "—";
const sample = (p, i) => p.callMs ? timeFormat.format(p.callMs[i]) + " ms" : rate(p.speed[i]);
const counts = (groups, programs) => join([
  groups + " " + (groups === 1 ? ui.family : ui.families),
  programs + " " + (programs === 1 ? ui.program : ui.programs),
]);

// Preserve product names and version numbers. Only translate catalogue annotations.
const annotations = {
  "ESB II board": ui.board, German: ui.german, Dutch: ui.dutch, levels: ui.levels,
  prototype: ui.prototype, early: ui.early, modified: ui.modified, set: ui.set, "rev.": ui.revision,
};
function localName(name) {
  return name.replace(/\([^)]+\)/g, part => part.replace(
    /ESB II board|German|Dutch|levels|prototype|early|modified|set(?= \d)|rev\./g,
    key => annotations[key]));
}
const slow = p => p.speed.length ? Math.min(...p.speed) : null;
const fast = p => p.speed.length ? Math.max(...p.speed) : null;
const decade = p => Math.floor(p.year / 10) * 10;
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
    const original = p.name;
    p.name = localName(original);
    search.set(p.id, fold([p.id, original, p.name, p.author, p.maker, p.year, p.about[lang],
      ...keys.map(k => k + ".zip"), ...chips].join(" ")));
  }
  for (const group of families.values()) group.sort((a,b) => a.year - b.year || a.name.localeCompare(b.name, lang));
  const distinct = get => [...new Set(profiles.map(get).filter(Boolean))].sort();
  for (const maker of distinct(p => p.maker)) $("maker").add(new Option(maker));
  for (const d of distinct(decade)) $("decade").add(new Option(d + "–" + (d + 9), d));
  const years = distinct(p => p.year);
  $("period").textContent = ui.period + " / " + years[0] + " — " + years.at(-1);
  $("version").textContent = "FemtoChess " + version;
  const preview = profiles.filter(p => p.development).length;
  const release = $("release");
  release.setAttribute("aria-label", ui.version);
  release.add(new Option(ui.allVersions, ""));
  release.add(new Option(version + " (" + (profiles.length - preview) + ")", "stable"));
  release.add(new Option(ui.development + " (" + preview + ")", "development"));
  release.hidden = !preview;
  release.onchange = render;
  const cartridge = $("cartridge");
  const modules = new Set(profiles.flatMap(p => p.modules));
  cartridge.setAttribute("aria-label", ui.modules);
  cartridge.add(new Option(ui.allModules, ""));
  for (const id of [...modules].sort()) cartridge.add(new Option(id + ".zip", id));
  cartridge.onchange = render;
  $("totals").textContent = join([counts(families.size, profiles.length),
    Object.keys(files).length + " " + ui.sets, modules.size + " " + ui.modules]);
  if (preview) $("totals").append(document.createElement("br"),
    join([release.options[1].text, release.options[2].text]));
  photoIds = ["vcc", ...Object.keys(photos).filter(k => k !== "vcc")];
  showcase(0);
  $("filters").onsubmit = e => e.preventDefault();
  $("filters").oninput = render;
  $("illustrated").onchange = render;
  $("filters").onreset = () => {
    $("illustrated").checked = false;
    release.value = cartridge.value = "";
    expanded.clear();
    setTimeout(render, 0);
  };
  for (const mode of ["list","timeline"]) $(mode).onclick = () => {
    view = mode;
    for (const v of ["list","timeline"]) $(v).setAttribute("aria-pressed", v === view);
    render();
  };
  $("info").onclick = () => show(ui.guide, methodology());
  $("compare").onclick = comparison;
  $("compare").title = ui.select;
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
    `<div id="arrows"><button data-step="-1" aria-label="${ui.prev}">←</button>
     <button data-step="1" aria-label="${ui.next}">→</button></div>`;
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
    && (!$("release").value || $("release").value === (p.development ? "development" : "stable"))
    && (!$("cartridge").value || p.modules.includes($("cartridge").value))
    && words.every(w => search.get(p.id).includes(w));
}
function order(a,b) {
  const value = p => sort === "speed" ? slow(p) : sort === "peak" ? fast(p) : p[sort];
  const x = value(a), y = value(b);
  if (!x || !y) return Number(!x) - Number(!y);
  return direction * (typeof x === "number" ? x-y : x.localeCompare(y, lang, {numeric:true}));
}
function pick(p) {
  return `<input type="checkbox" data-pick="${p.id}" aria-label="${ui.compare} · ${esc(p.name)}" ${selected.has(p.id) ? "checked" : ""}>`;
}
function title(p) {
  return `<a href="#${p.id}">${esc(p.name)}</a>` +
    (p.development ? ` <small class="preview">${esc(ui.development)}</small>` : "");
}
function row(p, group) {
  const more = group && group.length > 1;
  const label = more ? `<button data-group="${p.family}" aria-expanded="${expanded.has(p.family)}">${group.length} ${ui.versions} ${expanded.has(p.family) ? "−" : "+"}</button>` : "";
  return `<tr class="${group ? "" : "child"}">
    <td class="pick">${pick(p)}</td>
    <td class="machine">${title(p)} ${label}<small>${esc(p.maker || ui.builtin)}</small></td>
    <td class="release-year">${p.year}</td><td class="author">${esc(p.author || "—")}</td>
    <td class="num">${p.elo ?? "—"}</td><td class="num speed">${rate(slow(p))}</td>
    <td class="num peak">${rate(fast(p))}</td>
    <td class="archive"><code>${esc(p.archive || ui.builtin)}</code></td></tr>`;
}
function table(groups) {
  const headers = [["name",ui.machine,"machine"],["year",ui.year,""],["author",ui.author,"author"],
    ["elo","Elo","num"],["speed","P4 ×","num"],["peak",ui.peak,"num peak"],["archive","ROM","archive"]];
  const head = headers.map(([key,label,css]) => `<th class="${css}" aria-sort="${key !== sort ? "none" : direction === 1 ? "ascending" : "descending"}"><button data-sort="${key}">${label}${key === sort ? direction === 1 ? " ↑" : " ↓" : ""}</button></th>`);
  const rows = groups.map(group => {
    const first = sort === "name" ? group.find(p => p.id === p.family) || group[0] : [...group].sort(order)[0];
    return {first, group};
  }).sort((a,b) => order(a.first,b.first));
  const body = rows.map(({first,group}) => row(first, group) + (expanded.has(first.family) ?
    group.filter(p => p !== first).map(p => row(p)).join("") : ""));
  return `<table><thead><tr><th class="pick" title="${ui.select}" aria-label="${ui.compare}">☑</th>${head.join("")}</tr></thead><tbody>${body.join("")}</tbody></table>`;
}
function timeline(profiles) {
  const years = new Map();
  for (const p of profiles.sort((a,b) => a.year-b.year || a.name.localeCompare(b.name, lang))) {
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
  $("count").textContent = counts(groups.length, profiles.length);
  $("results").innerHTML = !profiles.length ? `<p>${ui.empty}</p>`
    : view === "list" ? table(groups) : timeline(profiles);
  syncSelection();
}
function syncSelection() {
  for (const input of document.querySelectorAll("[data-pick]")) {
    input.checked = selected.has(input.dataset.pick);
    input.disabled = !input.checked && selected.size === limit;
  }
  $("compare").disabled = selected.size < 2;
  $("compare").textContent = ui.compare + (selected.size ? " (" + selected.size + ")" : "");
  $("floating").disabled = selected.size < 2;
  $("floating").textContent = $("compare").textContent;
  $("basket").hidden = !selected.size;
  $("basket").innerHTML = [...selected].map(id =>
    `<button data-remove="${id}">${esc(index.get(id).name)} ×</button>`).join("") +
    (selected.size < 2 ? ui.another : "");
}
function toggle(id) {
  if (selected.has(id)) selected.delete(id);
  else if (selected.size < limit) selected.add(id);
  syncSelection();
}

function methodology() {
  return `<p>${ui.ratings}
    <a href="https://github.com/RandyR99/mame_for_picochess">PicoChess ↗</a></p>
    <p>${ui.speed}</p>
    <p>${ui.measurements}</p>
    <p>${ui.findings}</p>
    <p>${ui.raw} (CSV)
    <a href="measurements.csv" download="corep4x-2026-12-23.csv">2026-12-23</a> ·
    <a href="additional.csv" download="corep4x-2026-12-27.csv">2026-12-27</a> ·
    <a href="${source}/issues/209">#209</a> ·
    <a href="${source}/tree/${data.version}/crates/retro/src">${ui.docs}</a></p>`;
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
    <strong>${esc(f.file)}</strong> · ${f.size.toLocaleString(lang)} ${ui.bytes} · CRC32 ${f.crc32}
    <code>${f.sha256}</code>
    <button data-copy="${f.sha256}">${ui.copyHash}</button></div>`);
  return `<details ${open ? "open" : ""}><summary>${esc(key)}.zip · ${files.length} ${files.length === 1 ? ui.file : ui.files}</summary>${files.join("")}</details>`;
}
function story(p) {
  return (data.history[p.id] || data.history[p.family])?.[lang] || p.about[lang];
}
const sampleA = ui.knight;
const maximum = ui.maximum;
function profile(p) {
  const variants = families.get(p.family);
  const opts = variants.map(v => `<option value="${v.id}" ${v===p ? "selected" : ""}>${esc(v.name)} · ${v.year} (${v.id})${v.development ? " · " + esc(ui.development) : ""}</option>`);
  const version = opts.length === 1 ? "" :
    `<select id="variants" aria-label="${ui.version}">${opts.join("")}</select>`;
  const facts = [[ui.year,p.year],["Elo",p.elo || "—"],[sampleA,sample(p,0)],
    ["1.g4",sample(p,1)],[maximum,rate(fast(p))]];
  const roms = p.archive ? `<h3>${ui.required} · ${esc(p.archive)}.zip</h3>
    <p class="rights">${esc($("rights").textContent)}</p>
    <p>${ui.hash}</p>
    ${archive(p.archive,true)}
    ${p.modules.length ? `<h3>${ui.optional}</h3>${p.modules.map(k => archive(k)).join("")}` : ""}
    ${p.development ? "" : `<p><a href="../#vintage">${ui.prepare} ↗</a></p>`}`
    : `<p>${ui.noRom}</p>`;
  show(join([p.maker || ui.builtin,p.id]), `<h2>${esc(p.name)}</h2>
    ${p.development ? `<p class="preview">${esc(ui.preview)} (${esc(data.version)})</p>` : ""}
    ${picture(p)}
    <p><strong>${esc(p.about[lang])}</strong></p><p>${esc(story(p))}</p>
    ${p.id === "microchess" ? '<a href="https://www.computerhistory.org/chess/early-microcomputer-chess/">Computer History Museum ↗</a>' : ""}
    <div class="tray">${version}<label>${pick(p)} ${ui.compare}</label>
    <button data-share>${ui.share}</button></div>
    <dl>${facts.map(([k,v]) => `<div><dt>${k}</dt><dd>${v}</dd></div>`).join("")}</dl>
    ${p.callMs ? `<p>${ui.elapsed}</p>` : ""}
    <details><summary>${ui.details}</summary>${methodology()}</details>
    ${roms}`);
}
function comparison() {
  const group = [...selected].map(k => index.get(k));
  const fields = [[ui.machine,p => title(p)], [ui.maker,p => esc(p.maker || ui.builtin)],
    [ui.year,p => p.year], [ui.author,p => esc(p.author || "—")],["Elo",p => p.elo ?? "—"],
    [sampleA,p => sample(p,0)],["1.g4",p => sample(p,1)],[maximum,p => rate(fast(p))],
    ["ROM",p => p.archive ? esc(p.archive)+".zip" : ui.builtin],
    [ui.modules,p => esc(p.modules.join(", ") || "—")],
    [ui.history,p => esc(story(p))]];
  show(ui.compare, `<div class="compare"><table style="--width:${group.length*142+84}px"><tbody>
    ${fields.map(([name,cell]) => `<tr><th scope="row">${name}</th>${group.map(p => `<td>${cell(p)}</td>`).join("")}</tr>`).join("")}
    </tbody></table></div>
    ${group.some(p => p.callMs) ? `<p>${ui.elapsed}</p>` : ""}
    <details><summary>${ui.info}</summary>${methodology()}</details>`);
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
      button.textContent = ui.copied;
    } catch { window.prompt(ui.copy,text); }
  }
}

try {
  const response = await fetch("catalogue.json");
  if (!response.ok) throw new Error(response.statusText);
  setup(await response.json());
} catch (error) {
  $("count").textContent = ui.unavailable;
  console.error(error);
}
