import assert from "node:assert/strict";

export async function checkConnections(page) {
  Object.assign(page.device.settings, {
    networks: ["<Wi-Fi>"],
    account: "user-235",
    computers: true,
    bridges: [{ id: "bridge1", name: "Desk" }],
  });
  await page.click("{settings}");
  assert.ok(page.text("#page").includes("<Wi-Fi>"));
  await page.click("{forget}");
  assert.equal(page.device.actions.at(-1).ssid, "<Wi-Fi>");
  await page.click("{sign-out}");
  assert.equal(page.device.actions.at(-1).account, "user-235");
  await page.click("{use-engine}");
  assert.equal(page.device.actions.at(-1).id, "bridge1");
  assert.equal(page.device.settings.computer, null);
  page.device.settings.computer = "bridge1";
  await page.click("{refresh-connections}");
  await page.click("{local-engine}");
  assert.equal(page.device.actions.at(-1).id, null);
}
