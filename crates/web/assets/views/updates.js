import { act } from "../api.js";
import { $, button, modal, node, row, sheet, title, wrap } from "../dom.js";
import { locale, t } from "../locale.js";

export function updateDialog(summary) {
  const dialog = $("modal"),
    headline = node("h3"),
    detail = node("p", "…"),
    feedback = node("p"),
    content = node("div"),
    meter = node("progress");
  meter.hidden = true;
  headline.setAttribute("role", "status");
  feedback.setAttribute("role", "alert");
  feedback.hidden = true;
  modal(title(t("updates")), headline, detail, meter, feedback, content);
  let page = 0,
    timer,
    last,
    pending = Promise.resolve();
  const active = () => dialog.open && sheet.contains(content);
  dialog.addEventListener("close", () => clearTimeout(timer), { once: true });

  function render(data) {
    page = data.page;
    summary.textContent = headline.textContent = data.headline;
    detail.textContent = data.enabled ? data.text : t("unavailable");
    detail.className = data.problem ? "update-error" : "";
    meter.hidden = data.progress == null;
    if (!meter.hidden) {
      meter.value = data.progress;
      meter.setAttribute("aria-label", data.headline);
    }
    // Leave controls and keyboard focus alone while only the byte count changes.
    const key = JSON.stringify([
      data.revision,
      page,
      data.enabled,
      data.choose,
      data.open,
      data.check,
      data.download,
      data.cancel,
    ]);
    if (key === last) return;
    last = key;
    content.replaceChildren();
    const change = (op, value, selected) =>
      queue(async () => {
        await act(op, value, { revision: data.revision, selected });
        if (op === "updates") {
          feedback.textContent = t("on-device");
          feedback.hidden = false;
        }
      });
    if (data.rows.length) {
      const list = node("div", "", "update-list");
      for (const item of data.rows) {
        const name = wrap("span", "", node("strong", item.label), node("small", item.value));
        if (item.offer == null) list.append(name);
        else {
          const box = node("input");
          box.type = "checkbox";
          box.checked = item.selected;
          box.disabled = !data.choose;
          box.onchange = () => change("updateChoice", item.offer, box.checked);
          list.append(wrap("label", "", box, name));
        }
      }
      content.append(list);
    }
    if (data.pages > 1) {
      const turn = (step) =>
        queue(() => {
          page += step;
        });
      const back = button(t("back"), () => turn(-1)),
        next = button(t("next"), () => turn(1));
      back.disabled = page === 0;
      next.disabled = page + 1 === data.pages;
      content.append(row(back, page + 1 + " / " + data.pages, next));
    }
    if (data.ready && data.open) content.append(node("p", t("confirm-restart")));
    const controls = row();
    if (data.download)
      controls.append(
        button(
          data.download,
          () => {
            if (confirm(data.headline + "\n" + data.download + " ?")) change("downloadUpdate");
          },
          "",
        ),
      );
    if (data.cancel) controls.append(button(data.cancel, () => change("cancelUpdate")));
    if (data.check)
      controls.append(button(data.check, () => change("check"), data.download ? "quiet" : ""));
    if (data.open)
      controls.append(
        button(t("open-on-device"), () => change("updates"), data.ready ? "" : "quiet"),
      );
    content.append(controls);
  }

  // Serialise taps with polling. A lost response only triggers a read, never a second write.
  function queue(action) {
    clearTimeout(timer);
    if (action) content.inert = true;
    pending = pending.then(async () => {
      clearTimeout(timer);
      if (!active()) return;
      let delay = 2500;
      if (action) {
        last = undefined;
        feedback.hidden = true;
        try {
          await action();
        } catch (error) {
          console.warn(error);
          feedback.textContent = t("update-refused");
          feedback.hidden = false;
        }
      }
      if (!active()) return;
      try {
        const data = await act("updateStatus", page, { lang: locale });
        if (!active()) return;
        render(data);
        content.inert = false;
        if (data.progress != null || data.checking) delay = 750;
      } catch (error) {
        console.warn(error);
        detail.textContent = t("offline");
        content.inert = true;
      }
      if (active()) timer = setTimeout(() => queue(), delay);
    });
  }
  queue();
}
