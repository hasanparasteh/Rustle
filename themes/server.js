import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { buildTheme } from "./build.js";

const {
  THEME = "react",
  SSR,
  API = "http://127.0.0.1:3000",
  PORT = "4000",
  CACHE_SECONDS = "30",
} = process.env;
const ttl = Number(CACHE_SECONDS);
if (!Number.isSafeInteger(ttl) || ttl < 0) throw Error("Invalid CACHE_SECONDS");
const builds = new Map();
function bundle(name, ssr) {
  const key = name + ssr;
  if (!builds.has(key))
    builds.set(
      key,
      buildTheme(name, ssr).catch((error) => {
        builds.delete(key);
        throw error;
      }),
    );
  return builds.get(key);
}

let active = {
  name: THEME,
  ssr: SSR === "1",
  cache_seconds: ttl,
  cache: new Map(),
};
let refreshAt = 0;
async function settings() {
  if (THEME === "managed" && Date.now() >= refreshAt) {
    const response = await fetch(API + "/theme", {
      signal: AbortSignal.timeout(5000),
    });
    if (!response.ok)
      throw Error("Managed themes require Rustle's admin feature");
    const { name, ssr, cache_seconds } = await response.json();
    if (
      name !== active.name ||
      ssr !== active.ssr ||
      cache_seconds !== active.cache_seconds
    )
      active = { name, ssr, cache_seconds, cache: new Map() };
    refreshAt = Date.now() + 1000;
  }
  return active;
}
const initial = await settings();
await bundle(initial.name, initial.ssr);
const css = await readFile("style.css", "utf8");

async function documentFor(path, entry, name, render) {
  const [collection, start = "0"] = path.split("?offset=");
  const offset = Number(start);
  const page = Array.isArray(entry)
    ? {
        title: collection === "/posts" ? "Posts" : "Pages",
        links: entry.map(({ slug, title }) => ({
          href: collection + "/" + slug,
          title,
        })),
      }
    : entry;
  if (page.links) {
    if (offset > 0)
      page.links.push({
        href: collection + "?offset=" + Math.max(0, offset - 50),
        title: "Newer",
      });
    if (entry.length === 50)
      page.links.push({
        href: collection + "?offset=" + (offset + 50),
        title: "Older",
      });
  }
  const title = page.title
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
  const content = render ? await render(page) : "";
  const data = render
    ? ""
    : `<script type="application/json" id="page">${JSON.stringify(page).replaceAll("<", "\\u003c")}</script>
    <script type="module" src="/theme.js?name=${name}"></script>`;
  return `<!doctype html><html lang="en"><meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>${title} · Rustle</title><style>${css}</style>
    <nav><strong>Rustle</strong><a href="/posts">Posts</a><a href="/pages">Pages</a></nav>
    <main dir="auto"><h1>${title}</h1><rustle-root>${content}</rustle-root></main>${data}</html>`;
}

createServer(async (req, res) => {
  const path = req.url === "/" ? "/posts" : req.url;
  if (req.method !== "GET" && req.method !== "HEAD")
    return res.writeHead(405).end();
  try {
    const url = path === "/theme.js" ? path + "?name=" + THEME : path;
    const asset = /^\/theme\.js\?name=(react|angular|vue|svelte)$/.exec(url);
    if (asset && (THEME === "managed" || (asset[1] === THEME && SSR !== "1"))) {
      const { script } = await bundle(asset[1], false);
      return res
        .writeHead(200, { "Content-Type": "text/javascript" })
        .end(script);
    }
    if (!/^\/(posts|pages)(\/[a-z0-9-]{1,128}|\?offset=\d{1,9})?$/.test(path))
      return res.writeHead(404).end();
    const { name, ssr, cache_seconds: ttl, cache } = await settings();
    let hit = cache.get(path);
    if (!hit || hit.until <= Date.now()) {
      const response = await fetch(API + path, {
        signal: AbortSignal.timeout(5000),
      });
      if (!response.ok) return res.writeHead(response.status).end();
      const { render } = await bundle(name, ssr);
      const html = await documentFor(path, await response.json(), name, render);
      hit = { html, until: Date.now() + ttl * 1000 };
      if (ttl && html.length <= 131072) {
        if (cache.size >= 128) cache.delete(cache.keys().next().value);
        cache.set(path, hit);
      }
    }
    res
      .writeHead(200, {
        "Content-Type": "text/html; charset=utf-8",
        "Cache-Control": "no-store",
      })
      .end(hit.html);
  } catch (error) {
    console.error(error);
    res.writeHead(502).end("Could not render content");
  }
}).listen(Number(PORT), "127.0.0.1", function () {
  console.log(`http://127.0.0.1:${this.address().port}`);
});
