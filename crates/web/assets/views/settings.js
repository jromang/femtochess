import { ask, changeReader, command, readers, settings } from "../api.js";
import {
  button,
  choose,
  download,
  iconButton,
  input,
  joined,
  node,
  notice,
  page,
  quiet,
  row,
  run,
  wrap,
} from "../dom.js";
import { languages, playerName, t } from "../locale.js";
import { navigate, underway } from "../router.js";
import { phoneAudio } from "../speech.js";
import { game, store } from "../store.js";
import { backups } from "./backup.js";
import { bookChoices, defaultPlay } from "./book.js";
import { updateDialog } from "./updates.js";

/** @import { Choice, Command, Permission, Settings } from "../api-types.d.ts" */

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
    ...(p.battery ? [node("p", p.battery)] : []),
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
    ...(p.books.length ? bookFields(p) : []),
  );

/** @param {Settings} p */
function bookFields(p) {
  const values = new Map(Object.entries(p.bookPlays));
  const controls = node("div");
  /** @param {string} book */
  function show(book) {
    controls.replaceChildren();
    if (book)
      controls.append(
        bookChoices(values.get(book) ?? defaultPlay, async (play) => {
          await command({ setBookPlay: { book, play } });
          values.set(book, play);
          notice(t("changes-saved"));
        }),
      );
  }
  const field = choose(t("book"), named(p.books), p.book ?? "", async (book) => {
    await command({ setBook: { book } });
    show(book);
    notice(t("changes-saved"));
  });
  show(p.book ?? "");
  return [field.label, controls];
}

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
    iconButton("▶", t("test-voice"), () => command("tryVoice")),
  );

/** @param {string} label @param {Command} change */
function request(label, change) {
  return button(label, async () => {
    await command(change);
    notice(t("confirm-on-device"));
  });
}

/** @param {Settings} p */
function connections(p) {
  const rows = [];
  if (p.wifi && p.networks) {
    for (const ssid of p.networks) {
      rows.push(row(node("bdi", ssid), request(t("forget"), { forgetNetwork: { ssid } })));
    }
  }
  if (p.lichess && p.account) {
    const account = p.account;
    rows.push(row(node("bdi", `@${account}`), request(t("sign-out"), { signOut: { account } })));
  }
  if (p.computers) {
    if (p.computer) rows.push(request(t("local-engine"), { useComputer: { id: null } }));
    for (const { id, name } of p.bridges) {
      const current = p.computer === id;
      rows.push(
        row(
          node("bdi", name),
          current ? node("strong", "✓") : request(t("use-engine"), { useComputer: { id } }),
          request(t("forget"), { forgetComputer: { id } }),
        ),
      );
    }
  }
  if (p.wifi || p.lichess || p.computers)
    rows.push(button(t("refresh-connections"), () => navigate("Settings")));
  return rows;
}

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
      ...(p.player?.startsWith("guest.") ? [] : [button(t("backup"), backups)]),
      button(t("updates"), () => updateDialog(updates)),
    ),
    ...connections(p),
    readerKeys(p),
  );
}

/** @param {Settings} p */
function readerKeys(p) {
  const box = node("details");
  const list = node("div");
  const personal = p.player && !p.player.startsWith("guest.");
  /** @type {Record<Permission,string>} */
  const names = {
    live: t("live-game"),
    library: t("reader-library"),
    progress: t("reader-progress"),
    catalogue: t("reader-catalogue"),
  };
  /** @param {Permission} scope @param {boolean} active */
  function control(scope, active) {
    const secret = node("div");
    const action = button("", async () => {
      action.disabled = true;
      try {
        const key = await changeReader(active ? { revoke: scope } : { grant: scope });
        active = !!key;
        if (key && secret.isConnected) {
          const field = input(t("reader-secret"), key.token);
          field.readOnly = true;
          field.autocomplete = "off";
          field.onclick = () => field.select();
          secret.replaceChildren(node("p", t("reader-secret")), field);
          field.select();
        } else secret.replaceChildren();
      } finally {
        refresh();
      }
    });
    function refresh() {
      action.textContent = t(active ? "reader-revoke" : "reader-grant");
      action.setAttribute("aria-label", joined(names[scope], action.textContent));
      action.disabled = !active && !personal && (scope === "library" || scope === "progress");
    }
    refresh();
    return wrap("div", "", row(node("strong", names[scope]), action), secret);
  }
  box.append(node("summary", t("reader-title")), node("p", t("reader-warning")), list);
  let generation = 0;
  box.ontoggle = () => {
    const opened = ++generation;
    list.replaceChildren();
    if (box.open)
      run(async () => {
        const active = await readers();
        if (opened !== generation || !box.isConnected) return;
        const scopes = /** @type {Permission[]} */ (Object.keys(names));
        list.replaceChildren(...scopes.map((scope) => control(scope, active.includes(scope))));
      });
  };
  return box;
}

async function history() {
  const first = await ask({ diagnostics: { before: null } });
  let { before } = first;
  const pages = [first.entries];
  // Read backwards so fresh messages cannot move the cursor or extend the download.
  while (before !== null && pages.length < 64) {
    const page = await ask({ diagnostics: { before } });
    pages.push(page.entries);
    if (page.before !== null && page.before >= before) break;
    before = page.before;
  }
  return { entries: pages.reverse().flat(), warnings: first.warnings, dropped: first.dropped };
}

/** @param {Settings} p */
function diagnostics({ version, card, free, audio, engines, lights, battery }) {
  const status = node("p");
  status.setAttribute("role", "status");
  const sensors = node("small");
  const update = () => {
    const { connected, actual, occupied, calibration } = game();
    const message =
      calibration === "certabo"
        ? t("calibrate-certabo")
        : t(connected ? "connected" : "board-disconnected");
    if (status.textContent !== message) status.textContent = message;
    const reading = connected && !calibration ? actual || occupied || "—" : "—";
    if (sensors.textContent !== reading) sensors.textContent = reading;
  };
  underway.refresh = update;
  update();
  return group(
    t("diagnostics"),
    status,
    node("p", `SD · ${free === null ? "—" : `${(free / GIB).toFixed(2)} GiB`}`),
    sensors,
    ...(lights ? [button("LED · 3 s", () => command("flashLights"))] : []),
    row(
      button(t("download"), async () => {
        const report = {
          version,
          card,
          free,
          audio,
          battery,
          connected: game().connected,
          engines,
        };
        const log = await history();
        download(
          "diagnostics.json",
          JSON.stringify({ ...report, log }, null, 2),
          "application/json",
        );
      }),
    ),
  );
}

/** @param {Settings} p @param {string} current */
function players(p, current) {
  const active = p.players.find((choice) => choice.id === current.split(".")[0]);
  const list = node("div", "", "player-list");
  const actions = row();
  const info = node("p", active ? t("select-player") : t("guest-temporary"));
  const locked = !["ready", "failed"].includes(p.playerStatus);
  if (p.playerStatus === "loading") info.textContent = t("player-loading");
  if (p.playerStatus === "locked") info.textContent = t("player-locked");
  if (p.playerStatus === "failed" || p.playerStatus === "damaged")
    info.textContent = t("player-failed");
  const box = group(t("local-players"), list, actions, info);
  /** @param {Command} change */
  async function submit(change) {
    await command(change);
    for (const control of box.querySelectorAll("button,input"))
      control.setAttribute("disabled", "");
    info.textContent = t("player-loading");
  }
  for (const choice of [...p.players, { id: "guest", name: "Guest", elo: null, games: 0 }]) {
    const selected = choice.id === (active?.id ?? "guest");
    const pick = button(
      "",
      () => submit({ selectPlayer: { current, key: choice.id } }),
      quiet(selected),
    );
    pick.setAttribute("aria-pressed", String(selected));
    const name = playerName(choice.name);
    const avatar = node("i", choice.id === "guest" ? "?" : Array.from(name)[0].toUpperCase());
    avatar.setAttribute("aria-hidden", "true");
    const label = node("span", name);
    if (choice.elo !== null)
      label.append(node("small", `${choice.elo} · ${t("rated-games")} ${choice.games}`));
    else if (choice.id === "guest") label.append(node("small", t("temporary-guest")));
    else if (selected) label.append(node("small", t("player-active")));
    pick.append(avatar, label);
    pick.disabled = locked || selected;
    list.append(pick);
  }
  /** @param {boolean} rename */
  function edit(rename) {
    const field = input(t("player"), rename && active ? playerName(active.name) : "");
    field.required = true;
    field.maxLength = 32;
    field.setAttribute("aria-label", t("player"));
    const form = node("form");
    const save = node("button", t("save"));
    save.type = "submit";
    form.append(
      field,
      row(
        save,
        button(t("back"), () => navigate("Settings")),
      ),
    );
    form.onsubmit = (event) => {
      event.preventDefault();
      const data = { current, name: field.value };
      run(() => submit(rename ? { renamePlayer: data } : { addPlayer: data }));
    };
    actions.replaceChildren(form);
    field.select();
  }
  const add = button(t("new-player"), () => edit(false), "");
  add.disabled = locked || p.players.length >= p.playerLimit;
  const rename = button(t("rename-player"), () => edit(true));
  rename.disabled = locked || !active;
  actions.append(add, rename);
  return box;
}

/** The board's settings. */
export async function preferences() {
  const p = await settings();
  if (store.tab !== "Settings") return;
  const groups = [
    general(p),
    playing(p),
    ...(p.audio ? [audio(p)] : []),
    phoneAudio(p.voices.find((v) => v.id === p.voice)),
    system(p),
  ];
  if (p.player) groups.unshift(players(p, p.player));
  page.append(wrap("div", "grid", ...groups, diagnostics(p)));
}
