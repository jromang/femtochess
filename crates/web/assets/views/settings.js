import { act, settings } from "../api.js";
import { button, choose, download, indexed, node, notice, page, row, wrap } from "../dom.js";
import { languages, t } from "../locale.js";
import { navigate } from "../router.js";
import { game, store } from "../store.js";
import { backups } from "./backup.js";
import { updateDialog } from "./updates.js";

/** @import { Actions, Settings } from "../api-types.d.ts" */
/** @typedef {keyof Actions} Op */

const GIB = 1024 ** 3;

/** @type {Settings["sound"][]} In the order of the board's `sound` action. */
const sounds = ["Off", "Essential", "All"];
/** @type {Settings["tutor"][]} And of `tutor`. */
const tutors = ["off", "mistakes", "players"];

/**
 * A list whose choice goes to the board at once, as its place.
 * @param {string} text
 * @param {Op} op
 * @param {string[]} list
 * @param {number | null} selected
 */
const field = (text, op, list, selected) =>
  choose(text, indexed(list), selected, async (value) => {
    await act(op, Number(value));
    notice(t("changes-saved"));
  }).label;

/** A page that opens on the board. @type {(text: string, op: Op) => Node} */
const shortcut = (text, op) =>
  button(text, async () => {
    await act(op);
    notice(t("on-device"));
  });

/** A setting that goes from one value to the next. @type {(text: string, op: Op) => Node} */
const cycle = (text, op) =>
  button(text, async () => {
    await act(op);
    await navigate("Settings");
  });

/** @type {(heading: string, ...kids: Node[]) => HTMLElement} */
const group = (heading, ...kids) => wrap("article", "", node("h3", heading), ...kids);

/** @param {Settings} p */
const general = (p) =>
  group(
    t("on-device"),
    choose(t("language"), Object.entries(languages), p.language, (value) => act("language", value))
      .label,
    choose(
      t("time-zone"),
      p.zones.map((zone) => [zone, zone]),
      p.zone,
      (value) => act("zone", value),
    ).label,
    row(cycle(`◷ ${p.display[0] || "—"}`, "rest"), cycle(`☾ ${p.display[1] || "—"}`, "screen")),
  );

/** @param {Settings} p */
const playing = (p) =>
  group(
    t("play"),
    field(t("tutor"), "tutor", [t("off"), t("mistakes"), t("players")], tutors.indexOf(p.tutor)),
    row(
      cycle(`Maia · ${p.humanTime ? "◷" : "⚡"}`, "time"),
      cycle(`Vintage · ${p.speed}`, "speed"),
    ),
    ...(p.books.length ? [field(t("book"), "book", p.books, p.book)] : []),
  );

/** @param {Settings} p */
const audio = (p) =>
  group(
    t("sound"),
    field(t("sound"), "sound", [t("off"), t("essential"), t("all")], sounds.indexOf(p.sound)),
    field(t("voice"), "voice", [t("off"), ...p.voices], p.voice),
    field(t("voice"), "speak", [t("opponent"), t("all")], p.talk === "Both" ? 1 : 0),
    button("▶", () => act("sample")),
  );

/** @param {Settings} p */
function system(p) {
  const updates = node("p", p.updates);
  return group(
    `FemtoChess ${p.version}`,
    node("p", p.network),
    updates,
    row(
      ...(p.wifi ? [shortcut("Wi-Fi", "wifi")] : []),
      ...(p.lichess ? [shortcut("Lichess", "lichess")] : []),
      ...(p.uci ? [shortcut("UCI", "computers")] : []),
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
    ...(lights ? [button("LED · 3 s", () => act("lights"))] : []),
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
