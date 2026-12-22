import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";

export async function testAdmin(browser, api, site, token) {
  const page = await browser.newPage({ viewport: { width: 960, height: 680 } });
  page.setDefaultTimeout(4000);
  page.on("pageerror", console.error);
  page.on("dialog", (dialog) => dialog.accept());
  const click = (name) =>
    page.getByRole("button", { name, exact: true }).click();
  const status = (text) => page.getByText(text, { exact: true }).waitFor();
  const read = (path) => fetch(api + path);
  assert.equal(
    (await fetch(api + "/admin/theme", { method: "PUT" })).status,
    401,
  );
  assert.equal((await read("/settings/theme")).status, 404);
  await page.goto(api + "/admin");
  assert.equal(
    (await page.locator("img").evaluate((img) => img.naturalWidth)) > 0,
    true,
  );
  await page.fill("#token", "bad");
  await click("Sign in");
  await status("Invalid admin token");
  await page.fill("#token", token);
  await click("Sign in");
  for (const kind of ["post", "page"]) {
    if (kind === "page") await click("Pages");
    const path = "/" + kind + "s/fern";
    await click("New " + kind);
    await page.fill("#title", "A field guide to ferns");
    await page.fill("#slug", "fern");
    await page.fill("#body", "A new leaf");
    await page.click("summary");
    await page.fill("#fields", '{"tag":"green"}');
    await click("Save");
    await status("Draft");
    assert.equal((await read(path)).status, 404);
    await click("New " + kind);
    await page.fill("#title", "Duplicate");
    await page.fill("#slug", "fern");
    await click("Save");
    await status("That slug already exists");

    await click("Cancel");
    await page.click(".row");
    await page.check("#published");
    await click("Save");
    await page.waitForSelector(".row .live");
    const entry = await (await read(path)).json();
    assert.equal(entry.fields.tag, "green");
    if (kind === "post") {
      assert.match(
        await (await fetch(site + path)).text(),
        /theme.js\?name=react/,
      );
      await click("Themes");
      await page.selectOption("#framework", "svelte");
      await page.check("#ssr");
      await page.fill("#seconds", "0");
      await click("Save theme");
      await status("Theme saved");
      await delay(1100);
      assert.deepEqual(await (await read("/theme")).json(), {
        name: "svelte",
        ssr: true,
        cache_seconds: 0,
      });
      const html = await (await fetch(site + path)).text();
      assert.match(html, /<article>A new leaf<\/article>/);
      assert.doesNotMatch(html, /theme.js/);
      await page.setViewportSize({ width: 375, height: 720 });
      await click("Posts");
    }
    await page.click(".row");
    await click("Delete");
    await status("Deleted");
    assert.equal((await read(path)).status, 404);
  }
  await click("Sign out");
  await page.waitForSelector("#login:visible");
  await page.close();
  console.log("Admin OK");
}
