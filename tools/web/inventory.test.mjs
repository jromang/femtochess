import assert from "node:assert/strict";
import { test } from "node:test";
import { Page } from "./page.mjs";

test("checking an installed item is separate from the download", async (t) => {
  const page = await Page.open();
  t.after(() => page.close());
  const item = { id: "voices-fr", title: "<voice>", size: 512, status: "unchecked" };
  Object.assign(page.device.updates, { installed: [item] });
  await page.click("{settings}");
  await page.click("{updates}");
  page.says("#sheet", "{item-unchecked}");
  assert.ok(page.text("#sheet").includes(item.title));
  await page.click("{verify-item}", "#sheet");
  const check = page.device.actions.findLast((a) => a.op === "verifyItem");
  assert.deepEqual([check.id, check.revision], [item.id, page.device.updates.revision]);
  item.status = "repair";
  page.device.updates.revision++;
  await page.advance(2500);
  page.says("#sheet", "{item-repair}");
  assert.ok(!page.device.log.includes("downloadUpdate"));
  assert.deepEqual(page.warnings, []);
});
