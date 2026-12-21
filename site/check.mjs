// The website, as a person finds it: node site/check.mjs (after `npm ci` in app; it builds the site into _site itself).
// Every page at five widths in both themes: nothing wider than the screen, nothing missing, no error, every link to
// somewhere that exists, and the question on the front page answers.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
const root = new URL("..", import.meta.url).pathname, out = `${root}_site`;
const { chromium } = createRequire(`${root}app/package.json`)("playwright");
if (!process.env.BUILT) execFileSync("node", [`${root}site-build.mjs`, out], { stdio: ["ignore", "ignore", "inherit"] });
const types = { html: "text/html", js: "text/javascript", css: "text/css", svg: "image/svg+xml", webp: "image/webp", png: "image/png", woff2: "font/woff2", sh: "text/plain" };
const server = createServer((q, r) => {
  let f = out + decodeURI(q.url.split("?")[0]).replace(/^\/marigold/, "");
  if (existsSync(f) && statSync(f).isDirectory()) f += "/index.html";
  if (!existsSync(f)) return void r.writeHead(404).end();
  r.writeHead(200, { "content-type": types[f.split(".").pop()] ?? "text/plain" }).end(readFileSync(f));
}).listen(0, "127.0.0.1");
await new Promise((r) => server.on("listening", r));
const at = `http://127.0.0.1:${server.address().port}/marigold/`;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
const wrong = [];
try {
  await Promise.all(["light", "dark"].map(async (colorScheme) => {
    for (const page of ["index", "guide", "design"]) for (const width of [320, 390, 768, 1024, 1440]) {
      const p = await browser.newPage({ viewport: { width, height: 800 }, colorScheme }), where = `${page} ${width} ${colorScheme}`;
      p.on("console", (m) => m.type() === "error" && wrong.push(`${where}: ${m.text()}`));
      p.on("pageerror", (e) => wrong.push(`${where}: ${e}`));
      p.on("response", (r) => r.status() > 399 && wrong.push(`${where}: ${r.status()} ${r.url()}`));
      await p.goto(`${at}${page}.html`);
      const found = await p.evaluate(() => {
        const bad = [], wide = document.documentElement.scrollWidth - innerWidth;
        if (wide > 0) bad.push(`${wide}px wider than the screen`);
        if (document.querySelectorAll("h1").length !== 1) bad.push("not one h1");
        for (const e of document.querySelectorAll("a, button")) {
          const b = e.getBoundingClientRect();
          if (b.width && !e.textContent.trim() && !e.getAttribute("aria-label")) bad.push(`no name: ${e.outerHTML.slice(0, 80)}`);
          if (e.matches("button, .btn, header a") && b.width && b.height < 40) bad.push(`only ${Math.round(b.height)}px high: ${e.textContent}`);
        }
        for (const a of document.querySelectorAll('a[href^="#"]')) if (!document.querySelector(a.getAttribute("href"))) bad.push(`goes nowhere: ${a.getAttribute("href")}`);
        return { bad, links: [...document.querySelectorAll("a[href]")].map((a) => a.href).filter((h) => h.startsWith(location.origin)) };
      });
      wrong.push(...found.bad.map((b) => `${where}: ${b}`));
      if (width === 320 && colorScheme === "light") for (const l of new Set(found.links)) {
        const html = await (await fetch(l)).text().catch(() => ""), id = new URL(l).hash.slice(1);
        if (!html || (id && !html.includes(`id="${id}"`))) wrong.push(`${where}: goes nowhere: ${l}`);
      }
      if (page === "index" && (width === 1440 || width === 390)) {
        // The question on the page answers like the window does: by its button and by its number, and it can be asked again.
        await p.getByRole("button", { name: /^1\s*Yes$/ }).click();
        await p.getByRole("button", { name: "Ask me again" }).waitFor();
        await p.getByRole("button", { name: "Ask me again" }).click();
        await p.getByRole("button", { name: /^1\s*Yes$/ }).waitFor();
        await p.keyboard.press("3");
        await p.getByRole("button", { name: "Ask me again" }).waitFor();
      }
      await p.close();
    }
  }));
  // The guide's lines can be copied, and are what the installer says of itself.
  const guide = readFileSync(`${out}/guide.html`, "utf8"), install = readFileSync(`${out}/install.sh`, "utf8");
  const line = "curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh";
  assert.ok(guide.includes(line) && install.includes(line) && readFileSync(`${out}/index.html`, "utf8").includes(line), "the same line everywhere");
} finally { await browser.close(); server.close(); }
assert.deepEqual(wrong, []);
console.log("site check passed");
