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
        // With motion the question lies on the petal at the end of the first stage; go there as somebody who scrolls.
        await p.evaluate(() => { const s = document.querySelector(".pin"); document.documentElement.style.scrollBehavior = "auto"; scrollTo(0, s.offsetTop + (s.offsetHeight - innerHeight) * 0.9); });
        await p.waitForFunction(() => document.querySelector(".ask").hasAttribute("data-here"));
        await p.waitForTimeout(400);
        // One block: the headline and the answers begin and end together, and the block is in the middle of the screen.
        const q = await p.evaluate(() => { const b = (s) => document.querySelector(s).getBoundingClientRect(), h = b(".q .open h2"), o = b(".q ol"), all = b(".q .open"); return { left: Math.abs(h.left - o.left), right: innerWidth > 860 ? Math.abs(h.right - o.right) : 0, off: Math.abs((all.top + all.bottom) / 2 - innerHeight / 2), inside: all.top >= 0 && all.bottom <= innerHeight }; });
        if (q.left > 2 || q.right > 2 || q.off > 30 || !q.inside) wrong.push(`${where}: the question isn't one block in the middle: ${JSON.stringify(q)}`);
        // The question on the page answers like the window does: by its button and by its number, and it can be asked again.
        await p.getByRole("button", { name: /^1\s*Yes$/ }).click();
        await p.getByRole("button", { name: "Ask me again" }).waitFor();
        await p.getByRole("button", { name: "Ask me again" }).click();
        await p.getByRole("button", { name: /^1\s*Yes$/ }).waitFor();
        await p.keyboard.press("3");
        await p.getByRole("button", { name: "Ask me again" }).waitFor();
      }
      if (page === "index") {
        // Every picture is there, also those that load only when you come to them.
        for (const i of await p.locator("img:visible").all()) { await i.scrollIntoViewIfNeeded(); }
        const gone = await p.evaluate(async () => { const all = [...document.images].filter((i) => i.checkVisibility()); await Promise.all(all.map((i) => i.decode().catch(() => {}))); return all.filter((i) => !i.naturalWidth).map((i) => i.currentSrc); });
        if (gone.length) wrong.push(`${where}: missing pictures: ${gone}`);
      }
      await p.close();
    }
    // Animations off: nothing moves by itself, both screens are there, and nothing waits for a scroll to be seen.
    const calm = await browser.newPage({ viewport: { width: 1440, height: 900 }, colorScheme, reducedMotion: "reduce" });
    await calm.goto(`${at}index.html`);
    const found = await calm.evaluate(() => ({ running: document.getAnimations().length, stage: document.documentElement.classList.contains("stage"), wind: document.querySelector(".wind").checkVisibility(), roots: getComputedStyle(document.querySelector(".roots path")).strokeDasharray }));
    if (found.running || found.stage || found.wind || found.roots !== "none") wrong.push(`animations off: ${JSON.stringify(found)}`);
    await calm.close();
  }));
  // The guide's lines can be copied, and are what the installer says of itself.
  const guide = readFileSync(`${out}/guide.html`, "utf8"), install = readFileSync(`${out}/install.sh`, "utf8");
  const line = "curl -fsSL https://lukefrost112.github.io/marigold/install.sh | sh";
  assert.ok(guide.includes(line) && install.includes(line) && readFileSync(`${out}/index.html`, "utf8").includes(line), "the same line everywhere");
} finally { await browser.close(); server.close(); }
assert.deepEqual(wrong, []);
console.log("site check passed");
