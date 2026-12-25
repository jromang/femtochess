import { act, api } from "../api.js";
import { button, choose, download, indexed, node, notice, page, row, wrap } from "../dom.js";
import { languages, locale, t } from "../locale.js";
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
      notice(t("changes-saved"));
    });
  const shortcut = (text, op) =>
    button(text, async () => {
      await act(op);
      notice(t("on-device"));
    });
  const action = (text, op) =>
    button(text, async () => {
      await act(op);
      await navigate("Settings");
    });
  const group = (name, ...kids) => wrap("article", "", node("h3", name), ...kids);
  const audio = group(t("sound"));
  if (p.audio)
    audio.append(
      field(
        t("sound"),
        "sound",
        [t("off"), t("essential"), t("all")],
        ["Off", "Essential", "All"].indexOf(p.sound),
      ),
      field(t("voice"), "voice", [t("off"), ...p.voices], p.voice),
      field(t("voice"), "speak", [t("opponent"), t("all")], p.talk === "Both" ? 1 : 0),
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
    t("on-device"),
    choose(
      t("language"),
      languages.map((l, i) => [
        l,
        ["English", "Français", "Deutsch", "Italiano", "Español", "Nederlands"][i],
      ]),
      p.language,
      (v) => act("language", v),
    ),
    choose(
      t("time-zone"),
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
    t("play"),
    field(
      t("tutor"),
      "tutor",
      [t("off"), t("mistakes"), t("players")],
      ["off", "mistakes", "players"].indexOf(p.tutor),
    ),
    row(
      action("Maia · " + (p.humanTime ? "◷" : "⚡"), "time"),
      action("Vintage · " + p.speed, "speed"),
    ),
  );
  if (p.books.length) game.append(field(t("book"), "book", p.books, p.book));
  const updateSummary = node("p", p.updates);
  const system = group(
    "FemtoChess " + p.version,
    node("p", p.network),
    updateSummary,
    row(
      ...(p.wifi ? [shortcut("Wi-Fi", "wifi")] : []),
      ...(p.lichess ? [shortcut("Lichess", "lichess")] : []),
      ...(p.uci ? [shortcut("UCI", "computers")] : []),
      button(t("backup"), backups),
      button(t("updates"), () => updateDialog(updateSummary)),
    ),
  );
  const info = group(
    t("diagnostics"),
    node("p", store.state.connected ? t("connected") : t("board-disconnected")),
    node("p", "SD · " + (p.free == null ? "—" : (p.free / 1073741824).toFixed(2) + " GiB")),
    node("small", store.state.actual || "—"),
    ...(p.lights ? [button("LED · 3 s", () => act("lights"))] : []),
    row(
      button(t("download"), () =>
        download("diagnostics.json", JSON.stringify(report, null, 2), "application/json"),
      ),
    ),
  );
  page.append(wrap("div", "grid", general, game, ...(p.audio ? [audio] : []), system, info));
}
