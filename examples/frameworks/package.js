// Each output folder is an independent Rustle theme. The dependency list lets
// Rustle identify the framework even when the JavaScript bundle is minified.
import { mkdir, readFile, writeFile, copyFile } from "node:fs/promises";
import { themes, buildTheme } from "./build.js";

const { dependencies } = JSON.parse(await readFile("package.json", "utf8"));
const template = await readFile("index.html", "utf8");
const app = `<rustle-root>{{mount}}</rustle-root>
      <script type="application/json" id="page">{{page}}</script>
      {{client}}`;
const root = process.env.RUSTLE_ROOT ?? "packages";
for (const [name, framework] of themes) {
  const dir = `${root}/themes/${name}`;
  const dep = framework === "angular" ? "@angular/core" : framework;
  const { script } = await buildTheme(framework, false);
  await mkdir(dir + "/dist", { recursive: true });
  await writeFile(dir + "/theme.md", [
    "---", "name: " + name, "version: 1.0",
    "description: An editorial theme built with " + framework + ".",
    "features: Articles, Pages, Client and server rendering", "---"
  ].join("\n"));
  await writeFile(dir + "/package.json", JSON.stringify({dependencies: {[dep]: dependencies[dep]}}));
  const shell = template.replace("THEME_NAME", name);
  await writeFile(dir + "/dist/index.html", shell.replace("THEME_VIEW", app));
  if (framework === "angular") {
    // Angular sanitizes away block data attributes. Keep its list app and
    // use Rustle's article templates so author formatting survives intact.
    const article = shell.replace("THEME_VIEW", "{{content}}");
    for (const kind of ["post", "page"]) {
      await writeFile(`${dir}/dist/${kind}.html`, article);
    }
  }
  await writeFile(dir + "/dist/client.js", script);
  await copyFile("style.css", dir + "/dist/style.css");
  console.log(dir);
}
