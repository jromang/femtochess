import assert from "node:assert/strict";
import { test } from "node:test";
import { Device } from "./device.mjs";
import { Page } from "./page.mjs";

test("a direct ROM download needs consent and the phone receives the result", async (t) => {
  const device = new Device();
  const page = await Page.open({ device });
  t.after(() => page.close());
  await page.click("{vintage}");
  await page.click("{import}");
  await page.until(() => page.button("{rom-direct}"), "the import dialog should open");
  const link = "https://files.test/chips.zip";
  await page.fill(page.$$("#sheet input").at(-1), link);
  page.answers.confirm = false;
  await page.click("{rom-direct}");
  assert.ok(!device.log.includes("importRoms"));
  page.answers.confirm = true;
  await page.click("{rom-direct}");
  await page.until(() => device.log.includes("importRoms"), "the device should receive the link");
  assert.equal(device.actions.find((a) => a.op === "importRoms").url, link);
  page.says("#sheet", "{rom-finished}");
  assert.equal(device.roms.size, 0);
});

test("the first vintage computers are usable before the last page arrives", async (t) => {
  const device = new Device();
  const fetch = device.fetch;
  const { promise, resolve } = Promise.withResolvers();
  const offsets = [];
  device.fetch = async (url, options) => {
    if (!options?.body?.includes?.('"programs"')) return fetch(url, options);
    const {
      programs: { offset },
    } = JSON.parse(options.body);
    offsets.push(offset);
    if (offset) await promise;
    const {
      programs: [first],
    } = await (
      await fetch(url, { ...options, body: JSON.stringify({ programs: { offset: 0 } }) })
    ).json();
    const programs = Array.from({ length: offset ? 1 : 32 }, (_, i) => ({
      ...first,
      id: `set${offset + i}`,
      name: `Set ${offset + i}`,
    }));
    return Response.json({ programs });
  };
  const page = await Page.open({ device });
  t.after(() => page.close());
  await page.click("{vintage}");
  assert.deepEqual(offsets, [0, 32]);
  assert.equal(page.$$("article").length, 32);
  assert.ok(page.button("{random}").disabled);
  await page.fill("{search}", "Set 3");
  assert.equal(page.$$("article").length, 3);
  const first = page.$("article");
  resolve();
  await page.settle();
  assert.equal(page.$$("article").length, 4);
  assert.equal(page.$("article"), first);
  assert.equal(page.$('#page [role="status"]'), null);
  assert.ok(!page.button("{random}").disabled);
  await page.click("{play}");
  await page.click("{vintage}");
  assert.equal(page.$$("article").length, 33);
  assert.deepEqual(offsets, [0, 32]);
  assert.deepEqual(page.warnings, []);
});
