import { listFiles, request } from "../api.js";
import { maxFile, noteId } from "../backup.js";
import { button, choose, input, node, notice, paged, row, wrap } from "../dom.js";
import { Refusal } from "../errors.js";
import { t } from "../locale.js";
import { atPosition, firstDeparture, repertoireReplies, savedGame } from "../personal.js";
import { gameText } from "../pgn.js";
import { readStudy } from "../repertoire.js";
import { save, store, stored } from "../store.js";
import { exercise, mergeReviews } from "../training.js";
import { notation } from "../variations.js";
import { studyError } from "./repertoire.js";

// The card serves one PGN at a time. This index lives only for the current
// exploration, so following a move never triggers another library scan.
export function personalExplorer(move, replay) {
  const box = node("section", "", "personal");
  box.hidden = true;
  const status = node("small"),
    controls = row(),
    results = node("div");
  box.append(node("strong", t("my-games")), status, controls, results);
  let generation = 0,
    fen,
    report,
    render,
    updateTree;
  const toggle = button(t("my-games"), () => open(box.hidden));
  toggle.setAttribute("aria-pressed", "false");
  function open(on) {
    box.hidden = !on;
    toggle.setAttribute("aria-pressed", String(on));
    toggle.classList.toggle("active", on);
    render = updateTree = null;
    controls.replaceChildren();
    results.replaceChildren();
    status.textContent = "…";
    const version = ++generation;
    const active = () =>
      version === generation &&
      box.isConnected &&
      store.state &&
      !store.state.online &&
      !store.state.guest;
    if (on)
      return scan(active).catch((error) => {
        if (active()) {
          status.textContent = t("unavailable");
          throw error;
        }
      });
  }
  async function scan(active) {
    const headers = stored("headers"),
      games = [];
    let skipped = 0,
      limited = false,
      plies = 0,
      bytes = 0;
    const names = await listFiles("games", active, 2049);
    const utf8 = new TextEncoder(),
      decoder = new TextDecoder();
    files: for (const [index, name] of names.entries()) {
      if (!active()) return;
      if (index >= 2048 || games.length >= 2048) {
        limited = true;
        break;
      }
      status.textContent = index + " / " + names.length;
      let response;
      try {
        response = await request("file", name, { "X-Collection": "games" });
      } catch (error) {
        if (error.message !== "403" && error.message !== "404") throw error;
        skipped++;
        continue;
      }
      if (!active()) {
        await response.body?.cancel();
        return;
      }
      if (Number(response.headers.get("content-length")) > maxFile) {
        await response.body?.cancel();
        skipped++;
        continue;
      }
      const text = await response.text();
      for (const [part, raw] of text
        .trim()
        .split(/\r?\n\s*\r?\n(?=\[|\uFEFF\[)/)
        .entries()) {
        if (!active()) return;
        if (!raw) continue;
        const data = utf8.encode(raw);
        if (data.length > 65536) {
          skipped++;
          continue;
        }
        if (games.length >= 2048 || bytes + data.length > 8 * 1024 * 1024) {
          limited = true;
          break files;
        }
        try {
          // Detach this PGN from the source string, which can include large skipped games.
          const game = savedGame(decoder.decode(data), headers[noteId("games", name, part)]);
          plies += game.line.length - 1;
          if (plies > 100000) {
            limited = true;
            break files;
          }
          bytes += data.length;
          games.push(game);
        } catch {
          skipped++;
        }
        if (part % 8 === 7) await new Promise((r) => setTimeout(r, 0));
      }
    }
    if (!active()) return;
    status.textContent = [
      t("games") + " " + games.length,
      skipped ? t("skipped") + " " + skipped : "",
      limited ? t("index-limit-reached") : "",
    ]
      .filter(Boolean)
      .join(" · ");
    const player = input(t("search-by-player"));
    let book,
      side = "white",
      replies,
      revision = 0;
    const colour = choose(
      t("side"),
      [
        ["white", t("white")],
        ["black", t("black")],
      ],
      side,
      (value) => {
        side = value;
        replies = repertoireReplies(book, side);
        render();
      },
    );
    colour.hidden = true;
    const files = await listFiles("repertoires", active);
    if (!active()) return;
    const select = choose(
      t("repertoire"),
      [["", t("off")], ...files.map((name) => [name, name])],
      "",
      async (name) => {
        const id = ++revision;
        book = replies = null;
        colour.hidden = true;
        render();
        if (!name) return;
        try {
          const response = await request("file", name, {
            "X-Collection": "repertoires",
          });
          if (Number(response.headers.get("content-length")) >= 2 * 1024 * 1024) {
            await response.body?.cancel();
            throw new Refusal("repertoire-too-long");
          }
          const text = await response.text();
          if (!active() || revision !== id) return;
          book = readStudy(text);
          side = book[0].headers.Orientation?.toLowerCase() === "black" ? "black" : "white";
          replies = repertoireReplies(book, side);
          colour.querySelector("select").value = side;
          colour.hidden = false;
          render();
        } catch (error) {
          if (!active() || revision !== id) return;
          select.querySelector("select").value = "";
          studyError(error);
        }
      },
    );
    controls.append(player);
    if (files.length) controls.append(select, colour);
    function card({ game, ply }) {
      const { White, Black, Result, Date } = game.h;
      const item = node("div", "", "match");
      item.append(
        node("strong", (White || "?") + " – " + (Black || "?")),
        node(
          "small",
          [Date?.includes("?") ? null : Date, Result, game.line[ply].san]
            .filter(Boolean)
            .join(" · "),
        ),
      );
      const actions = row(button(t("replay"), () => replay(gameText(game), ply)));
      const miss = replies && firstDeparture(game, replies);
      if (miss) {
        const { move, choices } = miss;
        const parts = move.fen.split(" ");
        const label = parts[5] + (side === "white" ? ". " : "… ") + move.san;
        item.append(
          node(
            "small",
            t("first-departure") + " · " + label + " → " + [...choices.values()].join(", "),
          ),
        );
        actions.append(button(label, () => replay(gameText(game), miss.ply)));
        let answer = choices.keys().next().value;
        if (choices.size > 1)
          actions.append(choose(t("repertoire"), [...choices], answer, (v) => (answer = v)));
        actions.append(
          button(t("add-to-training"), () => {
            const task = exercise(move.fen, answer, side === "white" ? White : Black, move.uci);
            if (!task) return notice(t("no-exercises"));
            save("practiceReviews", mergeReviews(stored("practiceReviews"), [task]));
            notice(t("changes-saved"));
          }),
        );
      }
      item.append(actions);
      return item;
    }
    render = () => {
      const { matches, moves } = atPosition(games, fen, player.value, book ? side : undefined);
      results.replaceChildren(
        node("strong", t("position") + " · " + matches.length + " / " + games.length),
      );
      if (!matches.length) results.append(node("small", t("no-games")));
      else if (matches.length < 5) results.append(node("small", t("small-sample")));
      const comparison = node("div");
      // A late card read must not reset pagination or the chosen training answer.
      updateTree = () => {
        comparison.replaceChildren();
        const tree = new Map((report?.moves || []).map((m) => [m.uci, m]));
        const local = new Map(moves.map((m) => [m.uci, m]));
        const candidates = new Set([...local.keys(), ...tree.keys()]);
        if (candidates.size) {
          const table = node("table", "", "comparison");
          const header = table.createTHead().insertRow();
          for (const label of ["move", "my-games", "opening-tree"])
            header.append(node("th", t(label)));
          const body = table.createTBody();
          for (const uci of candidates) {
            const tr = body.insertRow();
            tr.insertCell().append(button(notation(fen, [uci]), () => move(uci)));
            for (const data of [local.get(uci), tree.get(uci)]) {
              const cell = tr.insertCell();
              cell.textContent = data ? [data.wins, data.draws, data.losses].join(" / ") : "—";
              if (data?.unknown) cell.append(node("small", "+ " + data.unknown + " ?"));
            }
          }
          comparison.append(
            node(
              "small",
              t("wins-draws-losses") +
                " · " +
                t(fen.split(" ")[1] === "w" ? "white" : "black") +
                " · ? " +
                t("unknown"),
            ),
            table,
          );
        }
        if (report && !report.sampleBusy) {
          const sample = report.sample;
          const [low, high] = sample?.range || [];
          comparison.append(
            node(
              "small",
              [
                t("opening-tree"),
                sample?.source,
                low == null ? "" : "Elo " + low + (high == null ? "+" : "–" + high),
                sample ? (sample.games ? t("top-eight-moves") : t("no-games")) : t("unavailable"),
              ]
                .filter(Boolean)
                .join(" · "),
            ),
          );
        }
      };
      updateTree();
      results.append(
        comparison,
        paged(matches, (items) => wrap("div", "", ...items.map(card))),
      );
    };
    player.oninput = render;
    render();
  }
  return {
    toggle,
    box,
    open,
    update(position, data) {
      if (fen === position && report && !report.sampleBusy && data) return;
      fen = position;
      report = data;
      if (data) updateTree?.();
      else render?.();
    },
  };
}
