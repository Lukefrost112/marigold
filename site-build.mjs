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
cpSync(new URL("app/src/orbit.svg", import.meta.url), `${out}/orbit.svg`);
for (const name of ["index", "guide", "design"]) {
  let page = readFileSync(`${out}/${name}.html`, "utf8");
  const swap = (from, to) => {
    if (page.split(from).length !== 2) throw new Error(`${name}: expected exactly one: ${from}`);
    page = page.replace(from, () => to);
  };
  // The front page has its own look (home.css, home.js); the guide and the design page share style.css.
  const script = { index: "home.js", design: "app.js" }[name] ?? "main.js", sheet = name === "index" ? "home.css" : "style.css";
  for (const [file, tag, rule, link] of [
    [sheet, "style", "style-src", `<link rel="stylesheet" href="${sheet}">`],
    [script, "script", "script-src", `<script src="${script}"></script>`],
  ]) {
    const text = readFileSync(`${out}/${file}`, "utf8");
    if (text.includes(`</${tag}`)) throw new Error(`${file} would end its own tag`);
    swap(link, `<${tag}>${text}</${tag}>`);
    swap(`${rule} 'self'`, `${rule} 'sha256-${createHash("sha256").update(text).digest("base64")}'`);
  }
  // The drawings place their parts with style attributes (--i, offset-path): each one is allowed by its hash, nothing else.
  const attributes = [...new Set([...page.matchAll(/ style="([^"]*)"/g)].map((m) => m[1].replaceAll("&quot;", '"').replaceAll("&amp;", "&")))];
  if (attributes.length) page = page.replace("style-src 'sha256-", () => `style-src 'unsafe-hashes' ${attributes.map((a) => `'sha256-${createHash("sha256").update(a).digest("base64")}'`).join(" ")} 'sha256-`);
  writeFileSync(`${out}/${name}.html`, page);
}
for (const f of ["style.css", "app.js", "main.js", "home.css", "home.js"]) rmSync(`${out}/${f}`);
execFileSync("npx", ["vite", "build", "--base", "./", "--outDir", resolve(out, "try"), "--emptyOutDir", "--logLevel", "warn"], { cwd: new URL("app/", import.meta.url), stdio: "inherit" });
