import { act, api, catalogue } from "../api.js";
import { $, button, choose, input, modal, node, notice, row, t, title, wrap } from "../dom.js";
import { navigate } from "../router.js";
import { save, store, stored } from "../store.js";

export async function setup(machine, profile, source, selectedName = "") {
  const base = await api("settings");
  const p = { ...base, ...profile };
  const shared = base.profiles;
  const local = stored("profiles");
  const fields = {};
  const message = node("p", "", "muted");
  const startButton = button("Start", () => launch(), "");
  const saveLocal = button("Save", () => saveAs("local"));
  const saveShared = button("Save on device", () => saveAs("device"));
  const duplicate = button("Duplicate", () => saveAs(source, true));
  const controls = [startButton, saveLocal, saveShared, duplicate];
  let pending = false;
  function validate() {
    const missing = Object.values(fields).find(
      (f) => !f.parentElement.hidden && f.selectedOptions[0]?.disabled,
    );
    message.textContent = missing ? missing.selectedOptions[0].textContent : "";
    for (const control of controls) control.disabled = !!missing || pending;
    if (shared.revision == null || (source !== "device" && shared.items.length >= shared.limit))
      saveShared.disabled = true;
    if (source === "device" && shared.items.length >= shared.limit) duplicate.disabled = true;
  }
  function option(name, label, values, current, change = validate) {
    const widget = choose(label, values, current, change);
    const select = widget.lastChild;
    fields[name] = select;
    if (current != null && !values.some(([id]) => String(id) === String(current))) {
      const absent = new Option(t("Unavailable") + " · " + current, current, false, true);
      select.add(absent);
      absent.disabled = true;
    }
    return widget;
  }
  const rating = input("Elo", p.elo);
  rating.type = "number";
  rating.min = 600;
  rating.max = 2600;
  rating.required = true;
  const vintageBox = node("div");
  let generation = 0;
  async function update() {
    const id = ++generation;
    const vintage = fields.engine.value === "Vintage";
    rating.parentElement.hidden = fields.engine.value !== "HumanLike";
    vintageBox.hidden = !vintage;
    fields.clock.parentElement.hidden = vintage;
    for (const key of ["level", "module", "vintage"]) delete fields[key];
    pending = vintage;
    validate();
    if (!vintage) return;
    const list = (await catalogue()).filter((m) => m.installed);
    if (id !== generation) return;
    const slot = node("div"),
      levelsBox = node("div");
    async function setLevel() {
      const chosen = fields.vintage.value;
      const item = list.find((m) => m.id === chosen);
      delete fields.level;
      delete fields.module;
      slot.replaceChildren();
      levelsBox.replaceChildren();
      pending = true;
      validate();
      if (!item) return;
      const levels = await act("levels", chosen);
      if (id !== generation || fields.vintage.value !== chosen) return;
      fields.clock.parentElement.hidden = levels.length > 0;
      if (levels.length)
        levelsBox.append(
          option(
            "level",
            "Level",
            levels.map((text, i) => [i + 1, text]),
            chosen === p.vintage ? p.level : 1,
          ),
        );
      const module = chosen === p.vintage ? p.module : "auto";
      if (item.modules.length || !["auto", "none"].includes(module))
        slot.append(
          option(
            "module",
            "Module",
            [["auto", "Auto"], ["none", "Off"], ...item.modules.map((m) => [m, m])],
            module,
          ),
        );
      pending = false;
      validate();
    }
    vintageBox.replaceChildren(
      option(
        "vintage",
        "Vintage",
        list.map((m) => [m.id, m.name]),
        machine || p.vintage,
        setLevel,
      ),
      levelsBox,
      slot,
    );
    await setLevel();
  }
  function values() {
    return {
      ...Object.fromEntries(Object.entries(fields).map(([k, v]) => [k, v.value])),
      elo: fields.engine.value === "HumanLike" ? +rating.value : base.elo,
      level: Number(fields.level?.value) || 1,
      module: fields.module?.value || "auto",
    };
  }
  function ready() {
    return fields.engine.value !== "HumanLike" || rating.reportValidity();
  }
  async function launch() {
    if (!ready() || (store.state.ply && !confirm(t("Replace the current game?")))) return;
    await act("start", null, values());
    $("modal").close();
    await navigate("Play");
  }
  async function saveAs(target, copy = false) {
    if (!ready()) return;
    const previous = !copy && source === target ? selectedName : "";
    const name = prompt(
      t("Profiles") + " · " + t(target === "device" ? "On device" : "This browser"),
      previous,
    )?.trim();
    if (!name) return;
    if (
      Array.from(name).length > 24 ||
      /\p{Cc}/u.test(name) ||
      Object.hasOwn(Object.prototype, name) ||
      name === "prototype"
    ) {
      message.textContent = t("Invalid profile name");
      return;
    }
    const names = target === "device" ? shared.items.map((p) => p.name) : Object.keys(local);
    if (name !== previous && names.includes(name)) {
      message.textContent = t("Name already used");
      return;
    }
    const next = values();
    if (target === "device") {
      try {
        await act("saveProfile", name, {
          ...next,
          previous,
          revision: shared.revision,
        });
      } catch {
        message.textContent = t("Could not save profile");
        return;
      }
    } else {
      if (previous && previous !== name) delete local[previous];
      local[name] = next;
      save("profiles", local);
    }
    notice("Changes saved");
    await setup(null, next, target, name);
  }
  function saved(target, name, data) {
    const pick = button("", () => setup(null, data, target, name));
    pick.textContent = name;
    const remove = button("Delete", async () => {
      if (!confirm(t("Delete") + " · " + name + "?")) return;
      if (target === "device") await act("deleteProfile", name, { revision: shared.revision });
      else {
        delete local[name];
        save("profiles", local);
      }
      await setup();
    });
    return row(
      pick,
      remove,
      ...(data.missing ? [node("small", t("Unavailable") + " · " + data.missing)] : []),
    );
  }
  const clocks = base.clockKeys.map((key, i) => [key, base.cadences[i]]);
  for (const key of [base.clock, ...shared.items.map((item) => item.clock)]) {
    if (!clocks.some(([v]) => v === key)) clocks.push([key, key]);
  }
  const selectedClock = profile?.clock ?? base.clockKeys[profile?.cadence] ?? base.clock;
  const choices = (ids, labels) => [["", "Off"], ...ids.map((id, i) => [id, labels[i]])];
  const packs = base.audio ? base.voicePacks : [];
  modal(
    title("New game"),
    ...(selectedName
      ? [
          node(
            "strong",
            selectedName + " · " + t(source === "device" ? "On device" : "This browser"),
          ),
        ]
      : []),
    option(
      "engine",
      "Opponent",
      base.engines.map((k) => [k, { HumanLike: "Maia", Strong: "Gaia", Vintage: "Vintage" }[k]]),
      machine ? "Vintage" : p.engine,
      update,
    ),
    wrap("label", "", "Elo", rating),
    vintageBox,
    option(
      "color",
      "Side",
      ["White", "Black", "Random"].map((k) => [k, k]),
      p.color,
    ),
    option("clock", "Time control", clocks, selectedClock),
    option(
      "tutor",
      "Tutor",
      [
        ["off", "Off"],
        ["mistakes", "Mistakes"],
        ["players", "Players"],
      ],
      p.tutor,
    ),
    ...(packs.length || profile?.voicePack
      ? [
          option(
            "voicePack",
            "Voice",
            choices(packs, base.voices),
            profile?.voicePack ?? packs[base.voice - 1] ?? "",
          ),
        ]
      : []),
    ...(base.books.length || profile?.bookFile
      ? [
          option(
            "bookFile",
            "Book",
            choices(base.bookFiles, base.books),
            profile?.bookFile ?? base.bookFiles[base.book] ?? "",
          ),
        ]
      : []),
    message,
    row(
      startButton,
      saveLocal,
      ...(base.card ? [saveShared] : []),
      ...(selectedName ? [duplicate] : []),
    ),
    ...(base.card
      ? [
          node("h3", t("On device") + " · " + shared.items.length + " / " + shared.limit),
          ...(shared.revision == null ? [node("small", t("Could not save profile"))] : []),
          ...shared.items.map((item) => saved("device", item.name, item)),
        ]
      : []),
    ...(Object.keys(local).length
      ? [
          node("h3", t("This browser")),
          ...Object.entries(local).map(([name, data]) => saved("local", name, data)),
        ]
      : []),
  );
  await update();
}

export async function sendPosition(fen, op, moves = "") {
  if (!confirm(t("Replace the current game?"))) return;
  await act(op, fen, { moves, confirmed: true, paused: store.state.paused });
  await navigate("Play");
}
