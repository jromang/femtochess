import { act, api } from "../api.js";
import { button, choose, download, indexed, node, notice, page, row, t, wrap } from "../dom.js";
import { languages } from "../locale.js";
import { navigate } from "../router.js";
import { store } from "../store.js";
import { backups } from "./backup.js";
import { updateDialog } from "./updates.js";

export async function preferences() {
  const p = await api("settings");
  if (store.tab !== "Settings") return;
  const field = (label, op, list, selected) =>
    choose(label, indexed(list), selected, async (v) => {
      await act(op, +v);
      notice("Changes saved");
    });
  const shortcut = (text, op) =>
    button(text, async () => {
      await act(op);
      notice("On device");
    });
  const action = (text, op) =>
    button(text, async () => {
      await act(op);
      await navigate("Settings");
    });
  const group = (name, ...kids) => wrap("article", "", node("h3", t(name)), ...kids);
  const audio = group("Sound");
  if (p.audio)
    audio.append(
      field(
        "Sound",
        "sound",
        ["Off", "Essential", "All"],
        ["Off", "Essential", "All"].indexOf(p.sound),
      ),
      field("Voice", "voice", ["Off", ...p.voices], p.voice),
      field("Voice", "speak", ["Opponent", "All"], p.talk === "Both" ? 1 : 0),
      button("▶", () => act("sample")),
    );
  const report = {
    version: p.version,
    card: p.card,
    free: p.free,
    audio: p.audio,
    connected: store.state.connected,
    engines: p.engines,
  };
  const general = group(
    "On device",
    choose(
      "Language",
      languages.map((l, i) => [
        l,
        ["English", "Français", "Deutsch", "Italiano", "Español", "Nederlands"][i],
      ]),
      p.language,
      (v) => act("language", v),
    ),
    choose(
      "Time zone",
      p.zones.map((z) => [z, z]),
      p.zone,
      (v) => act("zone", v),
    ),
    row(
      action("◷ " + (p.display[0] || "—"), "rest"),
      action("☾ " + (p.display[1] || "—"), "screen"),
    ),
  );
  const game = group(
    "Play",
    field(
      "Tutor",
      "tutor",
      ["Off", "Mistakes", "Players"],
      ["off", "mistakes", "players"].indexOf(p.tutor),
    ),
    row(
      action("Maia · " + (p.humanTime ? "◷" : "⚡"), "time"),
      action("Vintage · " + p.speed, "speed"),
    ),
  );
  if (p.books.length) game.append(field("Book", "book", p.books, p.book));
  const updateSummary = node("p", p.updates);
  const system = group(
    "FemtoChess " + p.version,
    node("p", p.network),
    updateSummary,
    row(
      ...(p.wifi ? [shortcut("Wi-Fi", "wifi")] : []),
      ...(p.lichess ? [shortcut("Lichess", "lichess")] : []),
      ...(p.uci ? [shortcut("UCI", "computers")] : []),
      button("Backup", backups),
      button("Updates", () => updateDialog(updateSummary)),
    ),
  );
  const info = group(
    "Diagnostics",
    node("p", store.state.connected ? t("Connected") : t("Board disconnected")),
    node("p", "SD · " + (p.free == null ? "—" : (p.free / 1073741824).toFixed(2) + " GiB")),
    node("small", store.state.actual || "—"),
    ...(p.lights ? [button("LED · 3 s", () => act("lights"))] : []),
    row(
      button("Download", () =>
        download("diagnostics.json", JSON.stringify(report, null, 2), "application/json"),
      ),
    ),
  );
  page.append(wrap("div", "grid", general, game, ...(p.audio ? [audio] : []), system, info));
}
