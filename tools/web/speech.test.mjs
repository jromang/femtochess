import assert from "node:assert/strict";
import { test } from "node:test";
import { Page } from "./page.mjs";

async function paired(t, local = true) {
  const page = await Page.open({ language: "fr-FR" });
  t.after(() => page.close());
  const messages = [];
  page.window.SpeechSynthesisUtterance = class {
    constructor(text) {
      this.text = text;
    }
  };
  page.window.speechSynthesis = {
    getVoices: () => [
      { lang: "fr-FR", localService: false },
      { lang: "fr-CA", localService: local },
    ],
    speak: (message) => messages.push(message),
    cancel: () => {},
  };
  await page.click("{settings}");
  await page.fill("{speech-volume}", "40");
  await page.fill("{speech-enable}", true);
  return { page, messages };
}

test("a local preview and one announcement per move, including a pending reply", async (t) => {
  const { page, messages } = await paired(t);
  assert.equal(messages.length, 1);
  assert.equal(messages[0].volume, 0.4);
  assert.equal(messages[0].lang, "fr-CA");
  await page.click("{play}");
  page.device.push({ ply: 1, last: "Nf3" });
  page.device.push({ pending: "e5" });
  page.device.push();
  page.device.push({ ply: 2, last: "e5", pending: undefined });
  await page.settle();
  assert.equal(messages.length, 3);
  assert.equal(messages[0].text, messages[1].text);
  page.device.drop();
  await page.advance(1600);
  assert.equal(messages.length, 3);
  page.device.push({ ply: 3, last: "O-O+" });
  await page.settle();
  assert.equal(messages.at(-1).text, page.said("{say-short} {say-check}"));
  page.device.push({ ply: 4, last: "exd1=Q#" });
  await page.settle();
  assert.ok(messages.at(-1).text.includes(page.said("{say-mate}")));
  page.device.push({ ply: 5, last: "Nf3", online: true });
  page.device.push({ ply: 6, last: "Nf3", online: false });
  await page.settle();
  assert.equal(messages.length, 5);
});

test("the board keeps its voice until a local preview ends and takes it back at zero volume", async (t) => {
  const { page, messages } = await paired(t);
  const calls = () => page.device.log.filter((name) => name.endsWith("Speech"));
  await page.fill("{speech-handover}", true);
  const cancelled = messages.at(-1);
  await page.fill("{speech-handover}", false);
  await page.fill("{speech-handover}", true);
  cancelled.onend();
  await page.settle();
  assert.deepEqual(calls(), []);
  messages.at(-1).onend();
  await page.settle();
  assert.deepEqual(calls(), ["takeSpeech"]);
  page.device.push();
  await page.settle();
  assert.equal(calls().length, 1);
  await page.advance(2500);
  page.device.push();
  await page.settle();
  assert.equal(calls().length, 2);
  await page.fill("{speech-volume}", "0");
  assert.equal(calls().at(-1), "returnSpeech");
  assert.equal(page.field("{speech-handover}").checked, false);
});

test("a move during speech renewal uses the next position without repeating the announcement", async (t) => {
  const { page, messages } = await paired(t);
  const requests = () => page.device.actions.filter(({ op }) => op === "takeSpeech");
  await page.fill("{speech-handover}", true);
  messages.at(-1).onend();
  await page.settle();
  await page.advance(2500);
  page.device.refused.set("takeSpeech", "staleGame");
  page.device.push();
  await page.settle();
  assert.equal(requests().length, 2);
  const spoken = messages.length;
  page.device.refused.delete("takeSpeech");
  page.device.push({ ply: 1, last: "Nf3" });
  await page.settle();
  page.device.push();
  await page.settle();
  assert.deepEqual(
    requests().map(({ game }) => game.ply),
    [0, 0, 1],
  );
  assert.equal(messages.length, spoken + 1);
  assert.equal(page.field("{speech-handover}").checked, true);
});

for (const reason of ["another game", "another refusal", "withdrawal"]) {
  test(`speech renewal stops after ${reason}`, async (t) => {
    const { page, messages } = await paired(t);
    await page.fill("{speech-handover}", true);
    messages.at(-1).onend();
    await page.settle();
    await page.advance(2500);
    page.device.refused.set("takeSpeech", "staleGame");
    page.device.push();
    await page.settle();
    if (reason === "withdrawal") await page.fill("{speech-handover}", false);
    page.device.push(reason === "another game" ? { id: page.device.state.id + 1 } : { ply: 1 });
    await page.settle();
    await page.advance(2500);
    page.device.push();
    await page.settle();
    assert.equal(page.field("{speech-handover}").checked, false);
    const attempts = page.device.log.filter((op) => op === "takeSpeech").length;
    assert.equal(attempts, reason === "another refusal" ? 3 : 2);
  });
}

test("a remote voice never receives a move", async (t) => {
  const { page, messages } = await paired(t, false);
  page.says("#notice", "{speech-unavailable}");
  assert.equal(page.field("{speech-enable}").checked, false);
  page.device.push({ ply: 1, last: "e4" });
  await page.settle();
  assert.equal(messages.length, 0);
});

test("card clips distinguish disambiguation, captures, special moves and intonation", async (t) => {
  const page = await Page.open();
  t.after(() => page.close());
  const { phrase } = await import("../../crates/web/assets/speech.js");
  await (await import("../../crates/web/assets/locale.js")).ready;
  assert.deepEqual(phrase("Nbd2").clips, ["piece.N", "file.b", "sq.d2.end"]);
  assert.deepEqual(phrase("R1xe5+").clips, ["piece.R", "rank.1", "takes", "sq.e5.mid", "check"]);
  assert.deepEqual(phrase("O-O-O#").clips, ["castle_long.mid", "mate"]);
  assert.deepEqual(phrase("O-O").clips, ["castle_short.end"]);
  assert.deepEqual(phrase("exd1=Q#").clips, [
    "file.e",
    "takes",
    "sq.d1.mid",
    "promo.Q.mid",
    "mate",
  ]);
  assert.deepEqual(phrase("dxe6", "4k3/8/8/3Pp3/8/8/8/4K3 w - e6 0 2").clips, [
    "file.d",
    "takes",
    "sq.e6.mid",
    "en_passant.end",
  ]);
  assert.equal(phrase("e4 arbitrary text"), null);
});

test("switching away during a transfer aborts the request and ignores its late failure", async (t) => {
  const { page, messages } = await paired(t);
  let signal;
  const original = globalThis.fetch;
  t.after(() => {
    globalThis.fetch = original;
  });
  globalThis.fetch = (url, options) => {
    if (!url.startsWith("/api/v1/voice?")) return original(url, options);
    signal = options.signal;
    return new Promise((_, reject) => {
      signal.addEventListener("abort", () => reject(signal.reason));
    });
  };
  page.window.AudioContext = class {
    createGain() {
      return { connect() {}, gain: {} };
    }
    async resume() {}
    async close() {}
  };
  await page.fill("{speech-card}", true);
  assert.equal(signal.aborted, false);
  assert.equal(page.field("{speech-handover}").disabled, true);
  await page.fill("{speech-card}", false);
  assert.equal(signal.aborted, true);
  assert.equal(page.field("{speech-enable}").checked, true);
  assert.equal(page.field("{speech-handover}").disabled, false);
  assert.equal(messages.length, 2);
  assert.ok(!page.device.log.includes("takeSpeech"));
});
