// A random walk that knows the controls: it presses what it has pressed least, types, switches, and answers come late.
// npm run walk -- [seconds] [seed,seed,...]   (CHROMIUM=<path>). Pictures of what it finds are in shots/. No finding is no proof.
import { mkdirSync } from "node:fs";
import { chromium } from "playwright";
import { preview } from "vite";
mkdirSync("shots", { recursive: true });
const secs = Number(process.argv[2] ?? 60), seeds = (process.argv[3] ?? "11,22,33").split(",").map(Number);
const server = await preview({ preview: { port: 4711, host: "127.0.0.1" } });
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
const queries = ["", "&asks", "&arranged&queue", "&ownwords", "&talks", "&real"];
const found = new Map(), pressed = new Map(); let steps = 0;
async function walk(seed) {
  let n = seed; const rnd = (k) => (n = (n * 48271) % 2147483647) % k, pick = (l) => l[rnd(l.length)];
  const end = Date.now() + secs * 1000;
  while (Date.now() < end) {
    const q = pick(queries), size = pick([90, 90, 100, 125]), w = pick([1400, 1180, 820, 560]);
    const page = await browser.newPage({ viewport: { width: w, height: pick([900, 620]) }, colorScheme: pick(["light", "dark"]) });
    const last = []; let typed = 0, nothing = 0;
    const bad = async (what) => { const key = what.replace(/\d+/g, "N").slice(0, 160); if (found.has(key)) return void found.get(key).n++; const f = `shots/walk-${found.size}.png`; found.set(key, { n: 1, what, q, size, w, last: last.slice(-14), f }); await page.screenshot({ path: f }).catch(() => {}); };
    // In the menu library: a key comes while its menu closes. Nothing is seen of it.
    page.on("pageerror", (e) => !/focusFirst/.test(e.stack ?? "") && void bad("threw: " + e.message + (e.stack ?? "").split("\n").slice(1, 3).join("|")));
    page.on("console", (m) => m.type() === "error" && void bad("console: " + m.text().slice(0, 300)));
    await page.addInitScript((size) => { try { localStorage.setItem("marigold-prefs", JSON.stringify({ size })); } catch { /* a page inside the page */ } }, size);
    await page.goto(`http://127.0.0.1:4711/?late=${1 + rnd(9999)}${q}`); await page.locator("nav button.row").first().waitFor();
    let calls = 0;
    for (let i = 0; i < 160 && Date.now() < end; i++) {
      steps++; const what = rnd(100);
      try {
        if (what < 55) {
          const all = await page.evaluate(() => [...document.querySelectorAll("button, [role=menuitem], [role=menuitemradio], [role=menuitemcheckbox], [role=option], [role=tab], [role=switch], [role=checkbox], [role=radio]")].map((e, i) => { e.dataset.walk = i; const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2, on = document.elementFromPoint(x, y); return !e.disabled && r.width && x > 0 && y > 0 && x < innerWidth && y < innerHeight && on && (e.contains(on) || on.contains(e)) ? { i, x, y, n: (e.getAttribute("aria-label") || e.textContent || "?").trim().slice(0, 40).replace(/\d+/g, "N") } : null; }).filter((e) => e && !/^(Minimi|Maximi|Close window)/.test(e.n)));
          // While a dialog closes there is nothing to press; that it stays so is the trouble.
          if (!all.length) { await page.keyboard.press("Escape"); await page.waitForTimeout(600); if (nothing++ > 1) { await bad("no button on the page"); break; } continue; }
          nothing = 0;
          const least = Math.min(...all.map((e) => pressed.get(e.n) ?? 0)), e = pick(all.filter((e) => (pressed.get(e.n) ?? 0) <= least + 1));
          pressed.set(e.n, (pressed.get(e.n) ?? 0) + 1); const how = rnd(12);
          last.push(`${how ? how === 1 ? "double" : how === 2 ? "right" : "press" : "press twice"} ${e.n}`);
          if (how === 1) await page.mouse.dblclick(e.x, e.y); else await page.mouse.click(e.x, e.y, how === 2 ? { button: "right" } : {}); if (!how) await page.mouse.click(e.x, e.y);
        } else if (what < 70) {
          const box = await page.evaluate(() => { const b = document.querySelector(".composer.say textarea"); if (!b || b.disabled || b.readOnly || document.querySelector("[role=dialog]")) return null; b.focus(); return document.activeElement === b ? b.getAttribute("aria-label") : null; });
          if (box) { const word = `w${typed++}<${box}>`; last.push("type " + word); await page.keyboard.insertText(word); if (rnd(2)) { last.push("Enter"); await page.keyboard.press(pick(["Enter", "Enter", "Control+Enter"])); } }
        } else if (what < 90) {
          const k = pick(["Escape", "Escape", "Control+k", "Control+j", "Control+i", "Control+.", "Control+b", "Control+f", "Control+1", "Control+2", "Control+3", "Control+4", "Shift+Tab", "Tab", "ArrowDown", "ArrowUp", "Enter", "F2", "Control+,", "Alt+ArrowDown", "1", "2", "3", "Control+Shift+n"]); last.push("key " + k); await page.keyboard.press(k);
        } else if (what < 94) { const s = { width: pick([1400, 820, 520]), height: pick([900, 560]) }; last.push(`window ${s.width}x${s.height}`); await page.setViewportSize(s); }
        else if (what < 97) { last.push("wait"); await page.waitForTimeout(800); }
        else { const r = await page.locator("nav button.row").nth(rnd(4)).boundingBox(); if (r) { last.push("drag"); await page.mouse.move(r.x + 40, r.y + 10); await page.mouse.down(); await page.mouse.move(r.x + 60, r.y + 90, { steps: 3 }); await page.mouse.up(); } }
      } catch (e) { if (!/closed|detached|navigat/i.test(String(e))) await bad("walker: " + String(e).slice(0, 200)); }
      await page.waitForTimeout(pick([0, 0, 20, 60, 250]));
      const s = await page.evaluate((from) => { const c = window.calls ?? []; return { calls: c.slice(from), at: c.length, wide: document.documentElement.scrollWidth - innerWidth, main: !!document.querySelector("nav, main, [role=main]"), empty: document.body.innerText.trim().length < 5, dialogs: document.querySelectorAll("[role=dialog][data-state=open]").length }; }, calls).catch(() => null);
      if (!s) { await bad("the page is gone"); break; } calls = s.at;
      for (const c of s.calls) { const m = /^(send|now|sendNow) (\S+) ([\s\S]*)$/.exec(c); if (m) for (const t of m[3].matchAll(/w\d+<([^>]*)>/g)) if (!t[1].includes(m[2])) await bad(`written for "${t[1]}", sent to ${m[2]}`); }
      if (s.wide > 0) await bad(`sticks out sideways by ${s.wide}`); if (s.empty) await bad("empty page"); if (s.dialogs > 1) await bad(`${s.dialogs} dialogs at once`);
    }
    // However it was left: four times Esc and a click on a session, and one can write or is told why not.
    try {
      for (let k = 0; k < 7; k++) { await page.keyboard.press("Escape"); await page.waitForTimeout(80); }
      await page.setViewportSize({ width: 1280, height: 900 }); await page.waitForTimeout(900);
      const row = page.locator('nav button.row[aria-label^="notes"]').first();
      if (await row.count()) { last.push("-> notes"); await row.click({ timeout: 3000 }); await page.waitForTimeout(900); const side = page.getByRole("region", { name: "Beside the chat" }).getByRole("button", { name: "Close" }).first(); if (await side.isVisible()) (await side.click({ timeout: 3000 }), await page.waitForTimeout(500)); const box = page.locator(".composer.say textarea"); if (!(await box.count())) await bad("no box to write in after going back to notes"); else if (await box.isEnabled()) { await box.click({ timeout: 3000 }); await page.keyboard.insertText("zz"); if (!(await box.inputValue()).includes("zz")) await bad("the box doesn't take what is typed"); } }
    } catch (e) { await bad("after the walk: " + String(e).split("\n").slice(0, 6).join(" ").slice(0, 400)); }
    await page.close();
  }
}
await Promise.all(seeds.map(walk));
for (const [k, f] of found) console.log(`\n## ${f.n}x ${f.what}\n   ${f.q} size ${f.size} width ${f.w} ${f.f}\n   ${f.last.join(" | ")}`);
console.log(`\n${steps} steps, ${pressed.size} controls, ${found.size} kinds of trouble`);
await browser.close(); await server.close(); process.exit(0);
