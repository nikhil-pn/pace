#!/usr/bin/env node
// Builds the static page into dist/. With --serve it also serves it locally.
import { cpSync, mkdirSync, rmSync } from "node:fs";

import { build, context } from "esbuild";

const FONTS = "node_modules/@fontsource-variable";
const PORT = 4173;

rmSync("dist", { recursive: true, force: true });
mkdirSync("dist/fonts", { recursive: true });
for (const path of ["data/ukraine.csv", "data/kochi.csv", "wasm"]) {
  cpSync(path, `dist/${path}`, { recursive: true });
}
for (const name of ["ukraine", "kochi", "live"]) {
  cpSync(`deployments/${name}.json`, `dist/deployments/${name}.json`);
}
for (const file of ["index.html", "style.css", "icon.svg"]) {
  cpSync(`web/${file}`, `dist/${file}`);
}
cpSync(
  `${FONTS}/bricolage-grotesque/files/bricolage-grotesque-latin-wght-normal.woff2`,
  "dist/fonts/bricolage.woff2",
);
cpSync(
  `${FONTS}/hanken-grotesk/files/hanken-grotesk-latin-wght-normal.woff2`,
  "dist/fonts/hanken.woff2",
);

const options = {
  entryPoints: ["web/main.js"],
  outdir: "dist",
  bundle: true,
  splitting: true, // the chain checker loads only when asked for
  minify: true,
  format: "esm",
  target: "es2022",
};
if (process.argv.includes("--serve")) {
  const server = await context(options);
  await server.serve({ servedir: "dist", host: "127.0.0.1", port: PORT });
  console.log(`http://localhost:${PORT}`);
} else {
  await build(options);
  console.log("built dist/");
}
