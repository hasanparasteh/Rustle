// Optional loopback-only renderer. The public HTTP server, routing, SEO,
// content validation and caching stay in Rustle.
import { createServer } from "node:http";
import { themes, buildTheme } from "./build.js";

const builds = new Map();
const server = createServer(async (req, res) => {
  const name = themes.get(req.url.slice(1));
  if (req.method !== "POST" || !name || req.headers["content-type"] !== "application/json") {
    res.writeHead(404).end();
    return;
  }
  try {
    let source = "";
    req.setEncoding("utf8");
    for await (const chunk of req) {
      source += chunk;
      if (source.length > 8 * 1024 * 1024) return res.writeHead(413).end();
    }
    const page = JSON.parse(source);
    if (!builds.has(name)) builds.set(name, buildTheme(name, true));
    const { render } = await builds.get(name);
    const html = await render(page);
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    res.end(`<div data-renderer="${name}">${html}</div>`);
  } catch (error) {
    console.error(error.message);
    res.writeHead(500).end();
  }
});
server.listen(Number(process.env.PORT ?? 4100), "127.0.0.1", () => {
  console.log(`http://127.0.0.1:${server.address().port}`);
});
