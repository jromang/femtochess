import { ask, command } from "../api.js";
import { $, button, modal, node, onceClosed, row, sheet, title, wrap } from "../dom.js";
import { explain } from "../errors.js";
import { locale, t } from "../locale.js";

/** @import { Command, Updates } from "../api-types.d.ts" */

/** When the board is asked again, in milliseconds. */
const DELAY = { busy: 750, idle: 2500 };

/**
 * The board's updates: chosen and downloaded from here, installed from there.
 * @param {HTMLElement} summary Where the settings say how things stand.
 */
export function updateDialog(summary) {
  new UpdateDialog(summary).open();
}

class UpdateDialog {
  headline = node("h3");
  detail = node("p", "…");
  feedback = node("p");
  content = node("div");
  meter = node("progress");
  /** The page of the list. */
  page = 0;
  /** What the content was drawn from. */
  drawn = "";
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  timer;
  /** The requests follow one another. @type {Promise<void>} */
  pending = Promise.resolve();

  /** @param {HTMLElement} summary */
  constructor(summary) {
    this.summary = summary;
    this.meter.hidden = this.feedback.hidden = true;
    this.headline.setAttribute("role", "status");
    this.feedback.setAttribute("role", "alert");
  }

  open() {
    const { headline, detail, meter, feedback, content } = this;
    modal(title(t("updates")), headline, detail, meter, feedback, content);
    onceClosed(() => clearTimeout(this.timer));
    this.queue();
  }

  isOpen() {
    return $("modal").open && sheet.contains(this.content);
  }

  /** @param {string} text */
  say(text) {
    this.feedback.textContent = text;
    this.feedback.hidden = false;
  }

  /**
   * Serialise taps with polling. A lost response only triggers a read, never a second write.
   * @param {() => unknown} [action]
   */
  queue(action) {
    clearTimeout(this.timer);
    if (action) this.content.inert = true;
    this.pending = this.pending.then(async () => {
      clearTimeout(this.timer);
      if (!this.isOpen()) return;
      if (action) await this.perform(action);
      if (!this.isOpen()) return;
      const delay = await this.refresh();
      if (this.isOpen()) this.timer = setTimeout(() => this.queue(), delay);
    });
  }

  /** @param {() => unknown} action */
  async perform(action) {
    this.drawn = "";
    this.feedback.hidden = true;
    try {
      await action();
    } catch (error) {
      console.warn(error);
      this.say(t(explain(error) ?? "try-again"));
    }
  }

  /** Draws what the board says. Answers when to ask again. */
  async refresh() {
    try {
      const data = await ask({ updates: { page: this.page, language: locale } });
      if (!this.isOpen()) return DELAY.idle;
      this.render(data);
      this.content.inert = false;
      return data.progress != null || data.checking ? DELAY.busy : DELAY.idle;
    } catch (error) {
      console.warn(error);
      this.detail.textContent = t(explain(error) ?? "offline");
      this.content.inert = true;
      return DELAY.idle;
    }
  }

  /** @param {Updates} data */
  render(data) {
    const { detail, meter } = this;
    this.page = data.page;
    this.summary.textContent = this.headline.textContent = data.headline;
    detail.textContent = data.enabled ? data.text : t("unavailable");
    detail.className = data.problem ? "update-error" : "";
    meter.hidden = data.progress === null;
    if (data.progress !== null) {
      meter.value = data.progress;
      meter.setAttribute("aria-label", data.headline);
    }
    // Leave controls and keyboard focus alone while only the byte count changes.
    const { revision, page, enabled, choose, open, check, download, cancel } = data;
    const key = JSON.stringify([revision, page, enabled, choose, open, check, download, cancel]);
    if (key === this.drawn) return;
    this.drawn = key;
    this.content.replaceChildren(
      ...(data.rows.length ? [this.offers(data)] : []),
      ...(data.installed.length ? [this.inventory(data)] : []),
      ...(data.pages > 1 ? [this.pager(data)] : []),
      ...(data.ready && data.open ? [node("p", t("confirm-restart"))] : []),
      this.controls(data),
    );
  }

  /**
   * Commands the board, which refuses if its plan has changed since.
   * @param {Exclude<Command, string>} change
   */
  change(change) {
    this.queue(async () => {
      await command(change);
      if ("openUpdates" in change) this.say(t("on-device"));
    });
  }

  /** @param {Updates} data */
  offers({ revision, choose, rows }) {
    const lines = rows.map(({ label, value, offer, selected }) => {
      const name = wrap("span", "", node("strong", label), node("small", value));
      if (offer === null) return name;
      const box = node("input");
      box.type = "checkbox";
      box.checked = selected === true;
      box.disabled = !choose;
      box.onchange = () => this.change({ chooseOffer: { revision, offer, selected: box.checked } });
      return wrap("label", "", box, name);
    });
    return wrap("div", "update-list", ...lines);
  }

  /** @param {Updates} data */
  inventory({ installed, revision, choose }) {
    const labels = {
      unchecked: t("item-unchecked"),
      matches: t("item-verified"),
      repair: t("item-repair"),
      unreadable: t("item-unreadable"),
    };
    const lines = installed.map(({ id, title, size, status }) => {
      const verify = button(
        t("verify-item"),
        () => this.change({ verifyItem: { revision, id } }),
        "quiet",
      );
      verify.disabled = !choose;
      verify.setAttribute("aria-label", `${t("verify-item")} · ${title}`);
      const detail = `${(size / 1048576).toFixed(2)} MiB · ${labels[status]}`;
      return row(wrap("span", "", node("strong", title), node("small", detail)), verify);
    });
    return wrap("div", "update-list", node("h3", t("installed")), ...lines);
  }

  /** @param {Updates} data */
  pager({ page, pages }) {
    const turn = (/** @type {number} */ step) =>
      this.queue(() => {
        this.page += step;
      });
    const back = button(t("back"), () => turn(-1)),
      next = button(t("next"), () => turn(1));
    back.disabled = page === 0;
    next.disabled = page + 1 === pages;
    return row(back, `${page + 1} / ${pages}`, next);
  }

  /** @param {Updates} data */
  controls(data) {
    const { revision, headline, download, cancel, check, open, ready } = data;
    const controls = row();
    if (download)
      controls.append(
        button(
          download,
          () => {
            if (confirm(`${headline}\n${download} ?`))
              this.change({ downloadUpdate: { revision } });
          },
          "",
        ),
      );
    if (cancel) controls.append(button(cancel, () => this.change({ cancelUpdate: { revision } })));
    if (check)
      controls.append(
        button(check, () => this.change({ checkUpdates: { revision } }), download ? "quiet" : ""),
      );
    if (open)
      controls.append(
        button(
          t("open-on-device"),
          () => this.change({ openUpdates: { revision } }),
          ready ? "" : "quiet",
        ),
      );
    return controls;
  }
}
