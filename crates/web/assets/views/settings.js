import { command, settings } from "../api.js";
import { button, choose, download, node, notice, page, row, wrap } from "../dom.js";
import { languages, t } from "../locale.js";
import { navigate } from "../router.js";
import { game, store } from "../store.js";
import { backups } from "./backup.js";
import { updateDialog } from "./updates.js";

/** @import { Choice, Command, Settings } from "../api-types.d.ts" */

const GIB = 1024 ** 3;

/**
 * A list whose choice goes to the board at once. The values are those that the board gave, or the
 * API's own words.
 * @template {string} Value
 * @param {string} text
 * @param {(readonly [Value, string])[]} entries
 * @param {Value} selected
 * @param {(value: Value) => Command} set
 */
const field = (text, entries, selected, set) =>
  choose(text, entries, selected, async (value) => {
    await command(set(/** @type {Value} */ (value)));
    notice(t("changes-saved"));
  }).label;

/** @param {Choice[]} choices */
const named = (choices) => choices.map(({ id, name }) => /** @type {const} */ ([id, name]));

/** A page that opens on the board. @type {(text: string, op: "openWifi" | "openLichess" | "openComputers") => Node} */
const shortcut = (text, op) =>
  button(text, async () => {
    await command(op);
    notice(t("on-device"));
  });

/** A setting that goes from one value to the next. @type {(text: string, op: "nextClockAtRest" | "nextScreenOff" | "toggleHumanTime" | "nextVintageSpeed") => Node} */
const cycle = (text, op) =>
  button(text, async () => {
    await command(op);
    await navigate("Settings");
  });

/** @type {(heading: string, ...kids: Node[]) => HTMLElement} */
const group = (heading, ...kids) => wrap("article", "", node("h3", heading), ...kids);

/** @param {Settings} p */
const general = (p) =>
  group(
    t("on-device"),
    choose(t("language"), Object.entries(languages), p.language, (language) =>
      command({ setLanguage: { language } }),
    ).label,
    choose(
      t("time-zone"),
      p.zones.map((zone) => [zone, zone]),
      p.zone,
      (zone) => command({ setTimeZone: { zone } }),
    ).label,
    row(
      cycle(`◷ ${p.clockAtRest ?? "—"}`, "nextClockAtRest"),
      cycle(`☾ ${p.screenOff ?? "—"}`, "nextScreenOff"),
    ),
  );

/** @param {Settings} p */
const playing = (p) =>
  group(
    t("play"),
    field(
      t("tutor"),
      [
        ["off", t("off")],
        ["mistakes", t("mistakes")],
        ["players", t("players")],
      ],
      p.tutor,
      (tutor) => ({ setTutor: { tutor } }),
    ),
    row(
      cycle(`Maia · ${p.humanTime ? "◷" : "⚡"}`, "toggleHumanTime"),
      cycle(`Vintage · ${p.speed}`, "nextVintageSpeed"),
    ),
    ...(p.books.length
      ? [field(t("book"), named(p.books), p.book ?? "", (book) => ({ setBook: { book } }))]
      : []),
  );

/** @param {Settings} p */
const audio = (p) =>
  group(
    t("sound"),
    field(
      t("sound"),
      [
        ["off", t("off")],
        ["essential", t("essential")],
        ["all", t("all")],
      ],
      p.sound,
      (sound) => ({ setSound: { sound } }),
    ),
    field(t("voice"), [["", t("off")], ...named(p.voices)], p.voice ?? "", (voice) => ({
      setVoice: { voice: voice || null },
    })),
    field(
      t("voice"),
      [
        ["opponent", t("opponent")],
        ["both", t("all")],
      ],
      p.talk,
      (talk) => ({ setTalk: { talk } }),
    ),
    button("▶", () => command("tryVoice")),
  );

/** @param {Settings} p */
function system(p) {
  const updates = node("p", p.updates);
  return group(
    `FemtoChess ${p.version}`,
    node("p", p.network),
    updates,
    row(
      ...(p.wifi ? [shortcut("Wi-Fi", "openWifi")] : []),
      ...(p.lichess ? [shortcut("Lichess", "openLichess")] : []),
      ...(p.computers ? [shortcut("UCI", "openComputers")] : []),
      button(t("backup"), backups),
      button(t("updates"), () => updateDialog(updates)),
    ),
  );
}

/** @param {Settings} p */
function diagnostics({ version, card, free, audio, engines, lights }) {
  const { connected, actual } = game();
  const report = { version, card, free, audio, connected, engines };
  return group(
    t("diagnostics"),
    node("p", t(connected ? "connected" : "board-disconnected")),
    node("p", `SD · ${free === null ? "—" : `${(free / GIB).toFixed(2)} GiB`}`),
    node("small", actual || "—"),
    ...(lights ? [button("LED · 3 s", () => command("flashLights"))] : []),
    row(
      button(t("download"), () =>
        download("diagnostics.json", JSON.stringify(report, null, 2), "application/json"),
      ),
    ),
  );
}

/** The board's settings. */
export async function preferences() {
  const p = await settings();
  if (store.tab !== "Settings") return;
  const groups = [general(p), playing(p), ...(p.audio ? [audio(p)] : []), system(p)];
  page.append(wrap("div", "grid", ...groups, diagnostics(p)));
}
