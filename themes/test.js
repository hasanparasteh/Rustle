import { chromium } from "playwright-core";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import assert from "node:assert/strict";
async function address(stream) {
  for await (const line of createInterface({ input: stream })) {
    const url = line.split(" ").pop();
    assert.match(url, /^http:\/\/127\.0\.0\.1:\d+$/);
    return url;
  }
  throw Error("Server exited before listening");
}

const token = "x".repeat(40);
const api = spawn("../target/debug/rustle", [], {
  env: {
    ...process.env,
    RUSTLE_TOKEN: token,
    RUSTLE_BIND: "127.0.0.1:0",
    DATABASE_URL: "sqlite::memory:",
  },
});
const API = await address(api.stderr);
const browser = await chromium.launch({ channel: "chrome", headless: true });
const body = "Hello </script><script>window.bad=true</script>";
try {
  if (process.argv.includes("--admin")) {
    const { testAdmin } = await import("./admin.test.js");
    const host = spawn("node", ["server.js"], {
      env: { ...process.env, PORT: "0", THEME: "managed", API },
      stdio: ["ignore", "pipe", "inherit"],
    });
    try {
      await testAdmin(browser, API, await address(host.stdout), token);
    } finally {
      host.kill();
    }
  }
  const publish = (body) =>
    fetch(API + "/admin/posts/test", {
      method: "PUT",
      headers: {
        Authorization: "Bearer " + token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ title: "Test & <hi>", body, published: true }),
    });
  assert.equal((await publish(body)).status, 200);
  for (const THEME of ["react", "vue", "angular", "svelte"])
    for (const SSR of ["1", "0"]) {
      const server = spawn("node", ["server.js"], {
        env: { ...process.env, CACHE_SECONDS: "1", PORT: "0", THEME, SSR, API },
        stdio: ["ignore", "pipe", "inherit"],
      });
      try {
        const url = await address(server.stdout);
        const page = await browser.newPage({ javaScriptEnabled: SSR === "0" });
        page.on("pageerror", console.error);
        page.setDefaultTimeout(3500);
        await page.goto(url);
        await page.click("main a");
        assert.equal(await page.locator("article").textContent(), body);
        assert.equal(await page.locator("h1").textContent(), "Test & <hi>");
        assert.equal((await fetch(url + "/admin/posts")).status, 404);
        if (THEME === "react" && SSR === "1") {
          const urlPost = url + "/posts/test";
          await fetch(urlPost);
          await publish("Changed");
          assert.match(await (await fetch(urlPost)).text(), /Hello/);
          await delay(1050);
          assert.match(await (await fetch(urlPost)).text(), /Changed/);
          await publish(body);
        }
        await page.close();
        console.log(THEME, SSR, "OK");
      } catch (e) {
        console.error(THEME, SSR, e);
        process.exitCode = 1;
      } finally {
        server.kill();
      }
    }
} finally {
  api.kill();
  await browser.close();
}
