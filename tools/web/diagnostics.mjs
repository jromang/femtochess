import assert from "node:assert/strict";

export async function checkDiagnostics(page) {
  Object.assign(page.device.settings, {
    battery: "3950 mV · -176 mA",
    networks: ["PrivateSSID"],
    account: "PrivateAccount",
    bridges: [{ id: "PrivateID", name: "PrivateName" }],
  });
  await page.click("{settings}");
  assert.ok(page.text("#page").includes(page.device.settings.battery));
  page.device.push({ calibration: "certabo" });
  assert.ok(page.text("#page").includes(page.words["calibrate-certabo"]));
  page.device.push({ calibration: undefined, connected: false });
  assert.ok(page.text("#page").includes(page.words["board-disconnected"]));
  page.device.push({ connected: true });
  assert.ok(!page.text("#page").includes(page.words["board-disconnected"]));
  await page.click("{download}");
  const file = page.downloads.at(-1);
  assert.equal(file.name, "diagnostics.json");
  const text = await file.blob.text();
  const report = JSON.parse(text);
  assert.equal(report.battery, page.device.settings.battery);
  assert.deepEqual(Object.keys(report).sort(), [
    "audio",
    "battery",
    "card",
    "connected",
    "engines",
    "free",
    "log",
    "version",
  ]);
  assert.equal(text.includes("Private"), false);
  assert.deepEqual(
    report.log.entries.map(({ seconds }) => seconds),
    [2, 5],
  );
  assert.equal(report.log.dropped, 1);
}
