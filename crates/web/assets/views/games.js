import { act, api, listFiles } from "../api.js";
import { noteId } from "../backup.js";
import { Chess } from "../chess.js";
import {
  $,
  button,
  choose,
  download,
  input,
  modal,
  node,
  notice,
  page,
  row,
  run,
  title,
  wrap,
} from "../dom.js";
import { t } from "../locale.js";
import { gameText, parserText, tagTexts } from "../pgn.js";
import { navigate } from "../router.js";
import { addRecord } from "../stats.js";
import { save, store, stored } from "../store.js";
import { mergeReviews, tutorExercises } from "../training.js";
import { backups } from "./backup.js";
import { importer, lichessImporter } from "./import.js";
import { editStudy } from "./repertoire.js";
import { startReview } from "./replay.js";
import { playerStats } from "./results.js";
import { trainingTools } from "./training.js";
import { temporary } from "./variations.js";

export async function games(mode) {
  const training = mode === "Train";
  const folder = training ? "games" : store.gameFolder;
  const search = input(training ? t("search-by-player") : t("search")),
    cards = node("div", "", "grid"),
    progress = node("p", "…", "muted");
  const names = [],
    results = [];
  const selected = new Set();
  const notes = stored("notes"),
    headers = stored("headers"),
    exercises = new Set();
  let read = 0,
    shown = 24,
    busy = false;
  const current = () => store.tab === mode && page.contains(cards);
  const filtered = () =>
    results.filter((item) =>
      (training ? item.player.toLocaleLowerCase() : item.key).includes(
        search.value.toLocaleLowerCase(),
      ),
    );
  function addExercise(item) {
    if (exercises.size >= 512 || exercises.has(item.key)) return;
    exercises.add(item.key);
    results.push(item);
  }
  const trainer = training
    ? trainingTools(filter, async () => {
        if (busy) return;
        await load(true);
        if (current()) return filtered();
      })
    : null;
  if (training) mergeReviews(stored("practiceReviews"), []).forEach(addExercise);
  async function stats() {
    const players = new Map();
    const matches = filtered();
    busy = true;
    try {
      for (const [i, item] of matches.entries()) {
        if (i && i % 25 === 0) {
          progress.textContent = i + " / " + matches.length;
          await new Promise((resolve) => setTimeout(resolve, 0));
          if (!current()) return;
        }
        addRecord(players, item);
      }
      const device = folder === "games" ? await act("progress") : null;
      if (current() && !store.state.online && !store.state.guest)
        modal(title(t("results")), playerStats(players, device));
    } finally {
      busy = false;
      if (current()) filter();
    }
  }
  function edit(item) {
    const fields = Object.entries(tagTexts).map(([key, id]) => [
      key,
      input(t(id), item.h[key] || ""),
    ]);
    modal(
      title(t("edit")),
      node("small", t("this-browser")),
      ...fields.map(([key, field]) => wrap("label", "", t(tagTexts[key]), field)),
      button(
        t("save"),
        () => {
          headers[item.id] = Object.fromEntries(fields.map(([k, f]) => [k, f.value]));
          save("headers", headers);
          item.edits = headers[item.id];
          Object.assign(item.h, item.edits);
          index(item);
          $("modal").close();
          filter();
        },
        "",
      ),
    );
  }
  function index(item) {
    item.key = [item.name, ...Object.values(item.h), notes[item.id]].join(" ").toLocaleLowerCase();
  }
  function makeCard(item) {
    if (trainer) return trainer.card(item);
    const { name, h, id } = item;
    const tree =
      folder === "repertoires"
        ? [button(t("edit-repertoire"), () => editStudy(name, item.part))]
        : [];
    if (item.unknown)
      return row(
        button(name, () => download(name, item.raw)),
        ...tree,
      );
    const details = [h.Date, h.Result, h.ECO, h.Opening, h.TimeControl].filter(Boolean).join(" · ");
    const card = wrap(
      "article",
      "",
      node("small", name),
      node(
        "h3",
        h.ChapterName ||
          (folder === "repertoires" && h.Event && h.Event !== "?"
            ? h.Event
            : h.White + " – " + h.Black),
      ),
      node("p", details),
    );
    const tag = input(t("tags"), notes[id] || "");
    tag.onchange = () => {
      notes[id] = tag.value;
      save("notes", notes);
      index(item);
    };
    const check = input(t("select"));
    check.type = "checkbox";
    check.checked = selected.has(id);
    check.onchange = () => {
      if (check.checked) selected.add(id);
      else selected.delete(id);
    };
    card.append(
      row(
        check,
        button(t("replay"), () => startReview(gameText(item)), ""),
        button("PGN", () => download(name, gameText(item))),
        ...tree,
        button(t("edit"), () => edit(item)),
        button("★", () => {
          tag.value = tag.value.includes("★") ? tag.value.replace("★", "") : "★ " + tag.value;
          tag.onchange();
        }),
      ),
      tag,
    );
    return card;
  }
  function filter() {
    const items = filtered();
    cards.replaceChildren(...items.slice(0, shown).map(makeCard));
    trainer?.update(items, busy);
    progress.textContent = training
      ? read < names.length
        ? read + " / " + names.length
        : ""
      : names.length
        ? read + " / " + names.length + " · " + items.length + " " + t("games")
        : t("no-games");
    const capped = training && exercises.size >= 512;
    if (capped) progress.textContent = t("exercise-limit-reached");
    else if (training && !items.length && read === names.length)
      progress.textContent = t(results.length ? "no-exercises" : "training-empty");
    more.hidden = shown >= items.length && (read >= names.length || capped);
    more.disabled = busy;
  }
  async function load(all = false) {
    if (busy) return;
    busy = true;
    trainer?.update(filtered(), true);
    more.disabled = true;
    try {
      while (
        read < names.length &&
        (!training || exercises.size < 512) &&
        current() &&
        (all || filtered().length < shown)
      ) {
        const name = names[read];
        const text = await api("file", name, { "X-Collection": folder });
        read++;
        if (!current()) return;
        for (const [part, raw] of text
          .trim()
          .split(/\r?\n\s*\r?\n(?=\[|\uFEFF\[)/)
          .entries()) {
          if (training && exercises.size >= 512) break;
          const game = new Chess();
          try {
            game.loadPgn(parserText(raw));
          } catch {
            if (!training)
              results.push({
                name,
                raw,
                edits: {},
                h: {},
                key: name.toLocaleLowerCase(),
                part,
                unknown: true,
              });
            continue;
          }
          const id = noteId(folder, name, part),
            edits = headers[id] || {};
          const item = {
            id,
            raw,
            name,
            edits,
            part,
            h: { ...game.getHeaders(), ...edits },
          };
          if (!training) {
            index(item);
            results.push(item);
          } else {
            for (const exercise of tutorExercises(game, item.h)) {
              addExercise(exercise);
              if (exercises.size >= 512) break;
            }
          }
        }
        progress.textContent = read + " / " + names.length;
      }
    } finally {
      busy = false;
      if (current()) filter();
    }
  }
  const more = button(t("next"), async () => {
    shown += 24;
    filter();
    await load();
  });
  const plain = input(t("main-line"));
  plain.type = "checkbox";
  search.oninput = () => {
    shown = 24;
    filter();
    run(() => load());
  };
  const exportGames = async () => {
    if (busy) return notice(t("try-again"));
    if (!selected.size) await load(true);
    if (!current()) return;
    const items = selected.size ? results.filter((item) => selected.has(item.id)) : filtered();
    if (items.length)
      download("FemtoChess.pgn", items.map((item) => gameText(item, plain.checked)).join("\n\n"));
  };
  page.append(
    row(
      ...(training
        ? []
        : [
            choose(
              t("collection"),
              [
                ["games", t("games")],
                ["repertoires", t("repertoire")],
              ],
              folder,
              (v) => {
                store.gameFolder = v;
                return navigate("Games");
              },
            ),
          ]),
      search,
      button(t("import"), importer, ""),
      ...(!training ? [button("Lichess", lichessImporter)] : []),
      ...(!training && folder === "repertoires"
        ? [button(t("new-repertoire"), () => editStudy())]
        : []),
      ...(training
        ? []
        : [
            ...(folder === "games"
              ? [button(t("personal-opening-explorer"), () => temporary(new Chess().fen(), true))]
              : []),
            button(t("download"), exportGames),
            button(t("backup"), backups),
            wrap("label", "row", plain, t("main-line")),
            button(t("results"), async () => {
              if (busy) return notice(t("try-again"));
              await load(true);
              if (current()) await stats();
            }),
          ]),
    ),
    ...(trainer ? [trainer.controls] : []),
    progress,
    cards,
    more,
  );
  more.hidden = true;
  names.push(...(await listFiles(folder, current)));
  if (!current()) return;
  await load();
}
