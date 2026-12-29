import { ask, catalogue, command, playable, settings } from "../api.js";
import { $, button, choose, input, joined, modal, node, notice, row, title, wrap } from "../dom.js";
import { explain } from "../errors.js";
import { t } from "../locale.js";
import { navigate } from "../router.js";
import { game, save, stored } from "../store.js";
import { bookChoices, defaultPlay } from "./book.js";

/** @import { Choice, ColorChoice, DeviceProfile, Engine, Profile, Program, Settings, Tutor } from "../api-types.d.ts" */
/** @typedef {Partial<Profile> & { cadence?: number, missing?: string | null }} Draft An older profile has the place of its clock in the board's list. */
/** @typedef {{ on: "browser" | "device", name: string }} Kept */
/** @typedef {[string | number, string]} Entry */

const MAX_NAME = 24;

/**
 * The dialog of a new game. It may start from a vintage machine or a profile; `kept` says which
 * one is being changed.
 * @param {{ machine?: string, profile?: Draft, kept?: Kept }} [start]
 */
export async function setup(start = {}) {
  await new NewGame(await settings(), start).open();
}

/**
 * Starts a game from a position, or from the last one of a line played from it.
 * @param {string} fen
 * @param {"play" | "analyse"} op
 * @param {string[]} [moves] In UCI.
 */
export async function sendPosition(fen, op, moves = []) {
  if (!confirm(t("replace-game"))) return;
  const { paused } = game();
  const start = { fen, moves: moves.join(" "), confirmed: { paused } };
  await command(op === "play" ? { play: start } : { analyse: start });
  await navigate("Play");
}

/** The name is a key of an object, and a word of the device's screen. @param {string} name */
const isName = (name) =>
  Array.from(name).length <= MAX_NAME &&
  !/\p{Cc}/u.test(name) &&
  !Object.hasOwn(Object.prototype, name) &&
  name !== "prototype";

class NewGame {
  /** @type {Record<string, ReturnType<typeof choose>>} What the player chooses, by its name in a profile. */
  fields = {};
  /** Whether the machine's levels are still asked for. */
  pending = false;
  /** Of the machines' lists: an answer to an older question is dropped. */
  generation = 0;

  /**
   * @param {Settings} base
   * @param {NonNullable<Parameters<typeof setup>[0]>} start
   */
  constructor(base, { machine, profile, kept }) {
    this.base = base;
    this.machine = machine;
    this.profile = profile;
    this.kept = kept;
    /** What the dialog shows first. */
    this.first = { ...base, ...profile };
    this.shared = base.profiles;
    /** @type {Record<string, Draft>} */
    this.local = stored("profiles");
    this.message = node("p", "", "muted");
    this.vintageBox = node("div");
    this.bookBox = node("div");
    this.plays = new Map(Object.entries(base.bookPlays));
    if (profile?.bookFile)
      this.plays.set(profile.bookFile, {
        bookSelection: profile.bookSelection ?? defaultPlay.bookSelection,
        bookMinimum: profile.bookMinimum ?? defaultPlay.bookMinimum,
        bookMoves: profile.bookMoves ?? defaultPlay.bookMoves,
      });
    this.rating = input("Elo", this.first.elo);
    this.rating.type = "number";
    this.rating.min = "600";
    this.rating.max = "2600";
    this.rating.required = true;
    this.ratingLabel = wrap("label", "", "Elo", this.rating);
    this.start = button(t("start"), () => this.launch(), "");
    this.saveLocal = button(t("save"), () => this.saveAs("browser"));
    this.saveShared = button(t("save-on-device"), () => this.saveAs("device"));
    this.duplicate = button(t("duplicate"), () => this.saveAs(kept?.on ?? "browser", true));
  }

  async open() {
    const { base, kept, shared, local } = this;
    modal(
      title(t("new-game")),
      ...(kept ? [node("strong", joined(kept.name, t(whereabouts(kept.on))))] : []),
      ...this.choices(),
      this.message,
      row(
        this.start,
        this.saveLocal,
        ...(base.card ? [this.saveShared] : []),
        ...(kept ? [this.duplicate] : []),
      ),
      ...(base.card
        ? [
            node("h3", joined(t("on-device"), `${shared.items.length} / ${shared.limit}`)),
            ...shared.items.map((item) => this.saved("device", item.name, item)),
          ]
        : []),
      ...(Object.keys(local).length
        ? [
            node("h3", t("this-browser")),
            ...Object.entries(local).map(([name, data]) => this.saved("browser", name, data)),
          ]
        : []),
    );
    await this.chooseEngine();
  }

  // ---- The fields ----

  choices() {
    const { base, first, profile, vintageBox, ratingLabel } = this;
    const voices = base.audio ? base.voices : [];
    const engines = { HumanLike: "Maia", Strong: "Gaia", Vintage: t("vintage") };
    /** @type {(choices: Choice[]) => Entry[]} */
    const orNone = (choices) => [["", t("off")], ...choices.map(entry)];
    return [
      this.option(
        "engine",
        t("opponent"),
        base.engines.map((engine) => [engine, engines[engine]]),
        this.machine ? "Vintage" : first.engine,
        () => this.chooseEngine(),
      ),
      ratingLabel,
      vintageBox,
      this.option(
        "color",
        t("side"),
        [
          ["White", t("white")],
          ["Black", t("black")],
          ["Random", t("random")],
        ],
        first.color,
      ),
      this.option("clock", t("time-control"), this.clocks(), this.clock()),
      this.option(
        "tutor",
        t("tutor"),
        [
          ["off", t("off")],
          ["mistakes", t("mistakes")],
          ["players", t("players")],
        ],
        first.tutor,
      ),
      ...(voices.length || profile?.voicePack
        ? [
            this.option(
              "voicePack",
              t("voice"),
              orNone(voices),
              profile?.voicePack ?? (base.audio ? base.voice : null) ?? "",
            ),
          ]
        : []),
      ...(base.books.length || profile?.bookFile
        ? [
            this.option(
              "bookFile",
              t("book"),
              orNone(base.books),
              profile?.bookFile ?? base.book ?? "",
              () => {
                this.showBook();
                this.validate();
              },
            ),
            this.bookBox,
          ]
        : []),
    ];
  }

  /** The board's clocks, then those that only a profile has. @returns {Entry[]} */
  clocks() {
    const { clocks, clock } = this.base;
    const others = [clock, ...this.shared.items.map((item) => item.clock)].filter(
      (key) => !clocks.some(({ id }) => id === key),
    );
    return [
      ...clocks.map(entry),
      ...[...new Set(others)].map((key) => /** @type {Entry} */ ([key, key])),
    ];
  }

  clock() {
    const { profile, base } = this;
    return profile?.clock ?? base.clocks[profile?.cadence ?? -1]?.id ?? base.clock;
  }

  /**
   * A list, where a value that is not offered any more stays, and keeps the game from starting.
   * @param {string} name
   * @param {string} text
   * @param {Entry[]} values
   * @param {string | number | undefined} current
   * @param {() => unknown} [change]
   */
  option(name, text, values, current, change = () => this.validate()) {
    const field = choose(text, values, current, change);
    this.fields[name] = field;
    if (current != null && !values.some(([id]) => String(id) === String(current))) {
      const absent = new Option(`${t("unavailable")} · ${current}`, String(current), false, true);
      field.select.add(absent);
      absent.disabled = true;
    }
    return field.label;
  }

  validate() {
    const { shared, kept } = this;
    const full = shared.items.length >= shared.limit;
    const missing = Object.values(this.fields).find(
      ({ label, select }) => !label.hidden && select.selectedOptions[0]?.disabled,
    );
    this.message.textContent = missing?.select.selectedOptions[0].textContent ?? "";
    for (const control of [this.start, this.saveLocal, this.saveShared, this.duplicate])
      control.disabled = !!missing || this.pending;
    if (shared.revision == null || (kept?.on !== "device" && full)) this.saveShared.disabled = true;
    if (kept?.on === "device" && full) this.duplicate.disabled = true;
  }

  // ---- A vintage opponent ----

  /** A machine has its levels, and often its own clock, in place of the rating and the clock. */
  async chooseEngine() {
    const { fields, vintageBox } = this;
    const generation = ++this.generation;
    const engine = fields.engine.select.value;
    this.showBook();
    const vintage = engine === "Vintage";
    this.ratingLabel.hidden = engine !== "HumanLike";
    vintageBox.hidden = !vintage;
    fields.clock.label.hidden = vintage;
    for (const key of ["level", "module", "vintage"]) delete fields[key];
    this.pending = vintage;
    this.validate();
    if (!vintage) return;
    const machines = (await catalogue()).filter(playable);
    if (generation !== this.generation) return;
    const levels = node("div"),
      modules = node("div");
    const change = () => this.chooseMachine(machines, levels, modules);
    vintageBox.replaceChildren(
      this.option(
        "vintage",
        t("vintage"),
        machines.map((m) => [m.id, m.name]),
        this.machine || this.first.vintage,
        change,
      ),
      levels,
      modules,
    );
    await change();
  }

  /**
   * @param {Program[]} machines
   * @param {HTMLElement} levelBox
   * @param {HTMLElement} moduleBox
   */
  async chooseMachine(machines, levelBox, moduleBox) {
    const { fields, first, generation } = this;
    const { select } = fields.vintage;
    const chosen = select.value;
    const item = machines.find((m) => m.id === chosen);
    delete fields.level;
    delete fields.module;
    moduleBox.replaceChildren();
    levelBox.replaceChildren();
    this.pending = true;
    this.validate();
    if (!item) return;
    const levels = await ask({ levels: { program: chosen } });
    if (generation !== this.generation || select.value !== chosen) return;
    const same = chosen === first.vintage;
    fields.clock.label.hidden = levels.length > 0;
    if (levels.length)
      levelBox.append(
        this.option(
          "level",
          t("level"),
          levels.map((text, i) => [i + 1, text]),
          same ? first.level : item.first_level,
        ),
      );
    const module = same ? first.module : "auto";
    if (item.modules.length || !["auto", "none"].includes(module))
      moduleBox.append(
        this.option(
          "module",
          t("module"),
          [
            ["auto", t("auto")],
            ["none", t("off")],
            ...item.modules.map((m) => /** @type {Entry} */ ([m, m])),
          ],
          module,
        ),
      );
    this.pending = false;
    this.validate();
  }

  // ---- What the dialog is for ----

  showBook() {
    const file = this.fields.bookFile?.select.value;
    const applies = this.fields.engine.select.value === "Strong";
    this.bookBox.replaceChildren();
    if (file && applies)
      this.bookBox.append(
        bookChoices(this.plays.get(file) ?? defaultPlay, (play) => this.plays.set(file, play)),
      );
  }

  /** @returns {Profile} */
  values() {
    const { fields, rating, base } = this;
    const chosen = (/** @type {string} */ name) => fields[name]?.select.value;
    const engine = /** @type {Engine} */ (chosen("engine"));
    return {
      engine,
      color: /** @type {ColorChoice} */ (chosen("color")),
      elo: engine === "HumanLike" ? Number(rating.value) : base.elo,
      vintage: chosen("vintage") || base.vintage,
      level: Number(chosen("level")) || 1,
      module: chosen("module") || "auto",
      clock: chosen("clock"),
      voicePack: chosen("voicePack") ?? "",
      bookFile: chosen("bookFile") ?? "",
      ...(this.plays.get(chosen("bookFile")) ?? defaultPlay),
      tutor: /** @type {Tutor} */ (chosen("tutor")),
    };
  }

  isReady() {
    return this.fields.engine.select.value !== "HumanLike" || this.rating.reportValidity();
  }

  async launch() {
    if (!this.isReady() || (game().ply && !confirm(t("replace-game")))) return;
    await command({ start: { profile: this.values() } });
    $("modal").close();
    await navigate("Play");
  }

  /**
   * Keeps the choices as a profile: in place of the one being changed, unless it is a copy.
   * @param {Kept["on"]} on
   */
  async saveAs(on, copy = false) {
    const { kept, shared, local, message } = this;
    const { revision } = shared;
    if (!this.isReady()) return;
    const previous = !copy && kept?.on === on ? kept.name : "";
    const name = prompt(joined(t("profiles"), t(whereabouts(on))), previous)?.trim();
    if (!name) return;
    if (!isName(name)) {
      message.textContent = t("invalid-profile-name");
      return;
    }
    const names = on === "device" ? shared.items.map((p) => p.name) : Object.keys(local);
    if (name !== previous && names.includes(name)) {
      message.textContent = t("name-already-used");
      return;
    }
    const profile = this.values();
    if (on === "device") {
      // Without a revision, the device keeps no profile.
      if (revision === null) return;
      try {
        await command({ saveProfile: { revision, name, replaces: previous || null, profile } });
      } catch (error) {
        console.warn(error);
        message.textContent = t(explain(error) ?? "try-again");
        return;
      }
    } else {
      if (previous && previous !== name) delete local[previous];
      local[name] = profile;
      save("profiles", local);
    }
    notice(t("changes-saved"));
    await setup({ profile, kept: { on, name } });
  }

  /**
   * @param {Kept["on"]} on
   * @param {string} name
   * @param {Draft | DeviceProfile} profile
   */
  saved(on, name, profile) {
    const { local } = this;
    const { revision } = this.shared;
    const remove = async () => {
      if (!confirm(`${t("delete")} · ${name}?`)) return;
      if (on === "browser") {
        delete local[name];
        save("profiles", local);
      } else if (revision !== null) await command({ deleteProfile: { revision, name } });
      await setup();
    };
    return row(
      button(name, () => setup({ profile, kept: { on, name } })),
      button(t("delete"), remove),
      ...(profile.missing ? [node("small", `${t("unavailable")} · ${profile.missing}`)] : []),
    );
  }
}

/** @param {Kept["on"]} on */
const whereabouts = (on) => (on === "device" ? "on-device" : "this-browser");

/** @param {Choice} choice @returns {Entry} */
const entry = ({ id, name }) => [id, name];
