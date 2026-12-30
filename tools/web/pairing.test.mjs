import assert from "node:assert/strict";
import { test } from "node:test";
import { Device, watching } from "./device.mjs";
import { Page } from "./page.mjs";

test("a bookmark opens a direct session without keeping a key across reloads", async (t) => {
  const device = new Device();
  device.direct = true;
  const page = await Page.open({ device, hash: "" });
  t.after(() => page.close());
  assert.ok(page.button("{new-game}"));
  assert.equal(page.$("#pair").hidden, true);
  assert.equal(page.window.sessionStorage.getItem("access"), null);
  device.drop();
  await page.advance(1500);
  assert.equal(page.$("#status").className, "live");
  assert.equal(page.window.sessionStorage.getItem("access"), null);
  assert.deepEqual(page.warnings, []);
});

test("a spectator link takes precedence over direct access", async (t) => {
  const device = new Device();
  device.direct = true;
  const page = await Page.open({ device, hash: watching });
  t.after(() => page.close());
  assert.equal(page.$$("#board .square").length, 64);
  assert.equal(page.button("{new-game}"), undefined);
  assert.deepEqual(device.log, []);
  assert.deepEqual(page.warnings, []);
});
