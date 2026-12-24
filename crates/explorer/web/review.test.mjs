// The Rust test supplies an offline, synthetic web and iOS product.
import assert from "node:assert/strict";
import { pathToFileURL } from "node:url";
import { chromium } from "playwright";

const browser = await chromium.launch();
try {
  const page = await browser.newPage({ offline: true, reducedMotion: "reduce" });
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  page.on("request", r => { if (!r.url().startsWith("file:")) errors.push(r.url()); });
  const url = pathToFileURL(process.argv[2]).href;
  await page.goto(url);
  const pictures = page.locator("#strip img");
  assert.equal(await pictures.count(), 2);
  assert.doesNotMatch(await page.locator("#checks").innerText(), /tab is selected/);
  await pictures.evaluateAll(imgs => Promise.all(imgs.map(i => i.decode())));
  assert.equal(await page.locator(".pin").count(), 1);
  await page.locator("#markers").click();
  assert.equal(await page.locator(".pin").isVisible(), false);
  await page.locator("#grid").click();
  await page.keyboard.press("ArrowRight");
  assert.match(await page.locator("#checks").innerText(), /Assigned/);
  await page.locator("#focus").click();
  assert.equal(await page.locator(".frame:visible").count(), 1);
  assert.match(page.url(), /#web\.assigned\/\d+\/2$/);
  const target = page.url();
  await page.locator("#expand").click();
  assert.ok(await page.locator("#zoom").isVisible());
  await page.keyboard.press("ArrowLeft");
  assert.match(page.url(), /\/1$/);
  await page.keyboard.press("Escape");
  await page.goto(target);
  await page.getByRole("button", { name: "View on iOS" }).click();
  assert.match(page.url(), /#ios\.assigned\/\d+\/2$/);
  assert.match(await page.locator("#checks").innerText(), /tab is selected/);
  await page.keyboard.press("ArrowLeft");
  assert.doesNotMatch(await page.locator("#checks").innerText(), /tab is selected/);
  await page.locator("#browse").click();
  await page.locator("#platforms button").filter({ hasText: "iOS" }).click();
  assert.equal(await page.locator(".tile").count(), 2);
  await page.locator("#skipStart").check();
  assert.equal(await page.locator(".tile").count(), 1);
  await page.locator("#skipStart").uncheck();
  await page.locator(".tile").first().click();
  assert.match(page.url(), /#ios\.assigned\/\d+\/1$/);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.locator("#menu").click();
  await page.locator("#search").fill("Assigned");
  await page.locator("#search").press("Enter");
  assert.ok(await page.locator("#menu").isVisible());
  assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
