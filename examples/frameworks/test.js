import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdtemp, rm } from "node:fs/promises";
import { createInterface } from "node:readline";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { themes } from "./build.js";

async function* addresses(stream) {
  for await (const line of createInterface({ input: stream })) {
    const url = line.split(" ").pop();
    assert.match(url, /^http:\/\/127\.0\.0\.1:\d+$/, line);
    yield url;
  }
  throw Error("Server exited before listening");
}

const token = randomBytes(32).toString("hex");
const root = await mkdtemp(join(tmpdir(), "rustle-themes-"));
const browser = await chromium.launch({ channel: "chrome" });
const renderer = spawn("node", ["server.js"], {
  env: { ...process.env, PORT: "0" },
  stdio: ["ignore", "pipe", "inherit"],
});
let api;
try {
  process.env.RUSTLE_ROOT = root;
  await import("./package.js");
  const sidecar = (await addresses(renderer.stdout).next()).value;
  const env = {
    ...process.env,
    RUSTLE_HOME: root,
    RUSTLE_BIND: "127.0.0.1:0",
    RUSTLE_SITE_BIND: "127.0.0.1:0",
    RUSTLE_TOKEN: token,
    DATABASE_URL: "sqlite::memory:",
  };
  for (const [name] of themes) env["RUSTLE_SSR_" + name] = sidecar + "/" + name;
  api = spawn("../../target/debug/rustle", [], { env });
  const lines = addresses(api.stderr);
  const apiURL = (await lines.next()).value;
  const site = (await lines.next()).value;
  const admin = async (path, data) => {
    const response = await fetch(apiURL + "/admin/" + path, {
      method: data ? "PUT" : "GET",
      headers: { Authorization: "Bearer " + token, "Content-Type": "application/json" },
      body: JSON.stringify(data),
    });
    assert.equal(response.status, 200);
    return response.json();
  };
  if (process.argv.includes("--admin")) {
    const { testAdmin } = await import("./admin.test.js");
    await testAdmin(browser, apiURL, site, token, root);
  }
  const body = "Hello </script><script>window.bad=true</script>";
  await admin("posts/test", {title:"Test & <hi>",body,published:true});
  const installed = await admin("themes");
  for (const [name, framework] of themes) {
    const info = installed.find(item => item.id === name);
    assert.equal(info.framework.toLowerCase(), framework);
    for (const ssr of [true, false]) {
      await admin("theme", {name,ssr,cache_seconds:10});
      const p = await browser.newPage({ javaScriptEnabled: !ssr });
      p.setDefaultTimeout(8000);
      p.on("pageerror", console.error);
      const response = await p.goto(site);
      assert.equal(response.status(), 200);
      await p.click('main a[href="/posts/test"]');
      await p.waitForSelector("article");
      assert.equal(await p.locator("article").textContent(), body);
      assert.equal(await p.locator("h1").textContent(), "Test & <hi>");
      assert.equal(await p.evaluate(() => window.bad), undefined);
      if (ssr) assert.equal(await p.locator("[data-renderer]").getAttribute("data-renderer"), framework);
      assert.equal((await fetch(site + "/posts/test")).headers.get("x-rustle-cache"), "hit");
      await p.close();
      console.log(name, framework, ssr ? "SSR" : "client", "passed");
    }
  }
} finally {
  api?.kill();
  renderer.kill();
  await browser.close();
  await rm(root,{recursive:true,force:true});
}
