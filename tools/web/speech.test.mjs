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

test("a remote voice never receives a move", async (t) => {
  const { page, messages } = await paired(t, false);
  page.says("#notice", "{speech-unavailable}");
  assert.equal(page.field("{speech-enable}").checked, false);
  page.device.push({ ply: 1, last: "e4" });
  await page.settle();
  assert.equal(messages.length, 0);
});
