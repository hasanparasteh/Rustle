import { build } from "esbuild";
import { readFile, unlink } from "node:fs/promises";

export const themes = new Map([
  ["Cedar", "react"],
  ["Iris", "vue"],
  ["Mosaic", "angular"],
  ["Dawn", "svelte"],
]);

export async function buildTheme(name, ssr) {
  if (!["react", "vue", "angular", "svelte"].includes(name))
    throw Error("Unknown THEME");
  const file = `./.theme-${name}-${process.pid}.mjs`;
  const result = await build({
    stdin: {
      contents:
        `import { render } from "./${name}";` +
        (ssr
          ? "export { render };"
          : "render(JSON.parse(document.getElementById('page').textContent));"),
      resolveDir: process.cwd(),
    },
    bundle: true,
    format: "esm",
    platform: ssr ? "node" : "browser",
    packages: ssr ? "external" : "bundle",
    minify: !ssr,
    outfile: file,
    write: ssr,
    alias: !ssr && name === "vue" ? { vue: "vue/dist/vue.esm-bundler.js" } : {},
    define: {
      SSR: String(ssr),
      ngDevMode: "false",
      __VUE_OPTIONS_API__: "true",
      __VUE_PROD_DEVTOOLS__: "false",
      __VUE_PROD_HYDRATION_MISMATCH_DETAILS__: "false",
    },
    plugins: [
      {
        name: "svelte",
        setup(builder) {
          builder.onLoad({ filter: /\.svelte$/ }, async ({ path }) => {
            const { compile } = await import("svelte/compiler");
            return {
              contents: compile(await readFile(path, "utf8"), {
                filename: path,
                generate: ssr ? "server" : "client",
              }).js.code,
            };
          });
        },
      },
    ],
  });
  if (!ssr) return { script: result.outputFiles[0].contents };
  try {
    return await import(file);
  } finally {
    await unlink(file);
  }
}
