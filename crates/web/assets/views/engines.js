import { button, checkbox, joined, node, wrap } from "../dom.js";
import { locale, t } from "../locale.js";
import { notation } from "../variations.js";

/** @import { Exploration, EngineLine } from "../api-types.d.ts" */

/** The player chooses bridges for this exploration only. The first result is the device analyst. */
export class EnginePanels {
  choices = node("div", "", "engine-choices");
  /** @type {Set<string>} */
  ids = new Set();
  /** @type {string | null} */
  selectedLine = null;
  /** @type {string | null} */
  shown = null;

  /**
   * @param {() => void} restart
   * @param {(uci:string) => void} play
   * @param {(uci:string|null) => void} point
   */
  constructor(restart, play, point) {
    this.restart = restart;
    this.play = play;
    this.point = point;
    this.choices.hidden = true;
  }

  /** @param {boolean} on */
  toggle(on) {
    this.choices.hidden = !on;
    if (!on && this.ids.size) {
      this.ids.clear();
      this.shown = null;
      this.choices.replaceChildren();
      this.restart();
    }
  }

  selected() {
    return [...this.ids];
  }

  reset() {
    this.selectedLine = null;
  }

  /** @param {Exploration} data */
  offer({ computers, maxExtra }) {
    const key = JSON.stringify(computers);
    if (this.shown === key) return;
    this.shown = key;
    for (const id of this.ids) if (!computers.some((c) => c.id === id)) this.ids.delete(id);
    this.choices.replaceChildren(
      node("small", t(computers.length ? "engine-sharing" : "engine-pair")),
    );
    const checks = computers.map(({ name, id }) => {
      const check = checkbox(name, id);
      check.checked = this.ids.has(id);
      check.onchange = () => {
        if (check.checked) this.ids.add(id);
        else this.ids.delete(id);
        limit();
        this.restart();
      };
      this.choices.append(wrap("label", "", check, name));
      return check;
    });
    const limit = () => {
      for (const check of checks) check.disabled = !check.checked && this.ids.size >= maxExtra;
    };
    limit();
  }

  /** @param {Exploration} data @param {string} fen */
  render(data, fen) {
    this.offer(data);
    const box = node("div", "", "engine-lines");
    const bar = node("progress");
    bar.hidden = true;
    bar.max = 1;
    bar.setAttribute("aria-label", t("evaluation-for-white"));
    box.append(node("small", t("evaluation-for-white")), bar);
    /** @type {{select:HTMLInputElement,point:()=>void}[]} */
    const radios = [];
    /**
     * @param {string|null} id
     * @param {string} source
     * @param {{depth:number, elapsedMs:number|null, lines: EngineLine[]}} result
     */
    const group = (id, source, { lines, depth, elapsedMs }) => {
      if (!lines.length && !data.otherEngines.length) return;
      const duration =
        elapsedMs == null
          ? null
          : (elapsedMs < 1000 ? elapsedMs : elapsedMs / 1000).toLocaleString(locale, {
              maximumFractionDigits: 2,
              style: "unit",
              unit: elapsedMs < 1000 ? "millisecond" : "second",
            });
      box.append(node("small", joined(source, depth > 0 && `${t("depth")} ${depth}`, duration)));
      for (const [index, { moves, score, dtz, share }] of lines.entries()) {
        const san = notation(fen, moves);
        if (!san) continue;
        const text = `${score + (dtz == null ? "" : ` · DTZ ${dtz}`)}  ${san}`;
        const select = node("input");
        select.type = "radio";
        select.name = "engine-line";
        select.value = JSON.stringify([id, index]);
        select.setAttribute("aria-label", joined(t("engine-arrow"), source, san));
        const point = () => {
          this.point(moves[0]);
          bar.hidden = share == null;
          if (share != null) {
            bar.value = share;
            bar.setAttribute("aria-valuetext", joined(source, score));
          }
        };
        select.onchange = () => {
          this.selectedLine = select.value;
          point();
        };
        radios.push({ select, point });
        box.append(
          wrap(
            "div",
            "engine-line",
            select,
            button(text, () => this.play(moves[0])),
          ),
        );
      }
    };
    group(null, data.source, data);
    for (const { computer, search } of data.otherEngines) {
      if (search.state === "complete") group(computer.id, computer.name, search);
      else {
        const status =
          search.state === "unavailable"
            ? "unavailable"
            : search.state === "queued"
              ? "engine-queued"
              : "analysing";
        box.append(node("small", joined(computer.name, t(status))));
      }
    }
    const active = radios.find((r) => r.select.value === this.selectedLine) ?? radios[0];
    if (active) {
      active.select.checked = true;
      active.point();
    } else this.point(null);
    box.hidden = !radios.length && !data.otherEngines.length;
    return box;
  }
}
