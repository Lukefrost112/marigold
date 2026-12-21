// node site-build.mjs <out>: the website, each page with its styles and script inside it. A browser that fails to fetch one
// file then still shows the page as it should be. The policy allows exactly these two, by their hash. The window that can be
// used in the page (try/) is the app itself, built with its made-up sessions: `npm ci` in app/ first.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const out = process.argv[2];
if (!out) throw new Error("usage: node site-build.mjs <out>");
rmSync(out, { recursive: true, force: true });
cpSync(new URL("site/", import.meta.url), out, { recursive: true, filter: (f) => !/\.mjs$|card\.html$/.test(f) });
for (const name of ["index", "guide", "design"]) {
  let page = readFileSync(`${out}/${name}.html`, "utf8");
  const swap = (from, to) => {
    if (page.split(from).length !== 2) throw new Error(`${name}: expected exactly one: ${from}`);
    page = page.replace(from, () => to);
  };
  const script = name === "design" ? "app.js" : "main.js";
  for (const [file, tag, rule, link] of [
    ["style.css", "style", "style-src", '<link rel="stylesheet" href="style.css">'],
    [script, "script", "script-src", `<script src="${script}"></script>`],
  ]) {
    const text = readFileSync(`${out}/${file}`, "utf8");
    if (text.includes(`</${tag}`)) throw new Error(`${file} would end its own tag`);
    swap(link, `<${tag}>${text}</${tag}>`);
    swap(`${rule} 'self'`, `${rule} 'sha256-${createHash("sha256").update(text).digest("base64")}'`);
  }
  writeFileSync(`${out}/${name}.html`, page);
}
for (const f of ["style.css", "app.js", "main.js"]) rmSync(`${out}/${f}`);
execFileSync("npx", ["vite", "build", "--base", "./", "--outDir", resolve(out, "try"), "--emptyOutDir", "--logLevel", "warn"], { cwd: new URL("app/", import.meta.url), stdio: "inherit" });
