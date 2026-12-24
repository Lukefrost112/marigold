// The pictures of the window on the website, from its made-up data: node site/shots.mjs (after `npm run build` in app).
// In light and dark, as WebP, into site/shots/. Nothing in them is real.
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const root = new URL("..", import.meta.url).pathname;
const { chromium } = createRequire(`${root}app/package.json`)("playwright");
const server = spawn("npx", ["vite", "preview", "--port", "4199", "--strictPort", "--host", "127.0.0.1"], { cwd: `${root}app`, stdio: "ignore", detached: true });
const at = "http://127.0.0.1:4199/";
mkdirSync(`${root}site/shots`, { recursive: true });
const go = (p, name) => p.locator(`nav button[aria-label^="${name}"]`).first().click();
const bridge = async (p) => { await go(p, "footbridge"); await p.getByText("Found it.").waitFor(); };
const quiet = (p) => p.evaluate(() => window.say.sessions({ rows: window.say.rows.map((r) => (r.name === "shopfront" ? { ...r, status: "working", activity: "Running npm test", doing: "Fixing the checkout page" } : r)) }));
const shots = {
  window: { q: "?arranged", width: 1360, height: 850, do: bridge },
  // The same window when nobody waits: the front page goes from this one to the one with a yellow row.
  calm: { q: "?arranged", width: 1360, height: 850, do: async (p) => { await quiet(p); await bridge(p); } },
  smallcalm: { q: "?arranged", width: 560, height: 800, do: async (p) => { await quiet(p); await go(p, "footbridge"); await p.getByText("Found it.").waitFor(); } },
  small: { q: "?arranged", width: 560, height: 800, do: async (p) => { await go(p, "shopfront"); await p.getByRole("button", { name: /Yes$/ }).waitFor(); } },
  question: { width: 1180, height: 760, do: async (p) => { await go(p, "shopfront"); await p.getByRole("button", { name: /Yes$/ }).waitFor(); }, only: (p) => p.locator(".dock") },
  running: { q: "?busy", width: 1600, height: 900, do: async (p) => { await bridge(p); }, only: (p) => p.getByRole("complementary", { name: "Overview" }) },
  files: { width: 1360, height: 850, do: async (p) => { await bridge(p); await p.getByRole("button", { name: /^Files/ }).click(); await p.getByRole("button", { name: /Show another file/ }).click(); await p.getByRole("menuitem", { name: "All changes" }).click(); await p.getByRole("region", { name: "Changed files" }).waitFor(); } },
  // The same session from both sides: the guest's window, and the owner's bar.
  guest: { q: "?remote", width: 1180, height: 760, do: async (p) => { await p.locator("nav button", { hasText: "footbridge" }).first().click(); await p.getByText("Found it.").waitFor(); } },
  here: { q: "?shares", width: 1360, height: 850, do: bridge, only: (p) => p.locator(".here") },
  first: { q: "?setup=no-claude", width: 1080, height: 720 },
};
const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
try {
  await new Promise((r) => setTimeout(r, 2500));
  const wanted = process.env.ONLY?.split(",");
  await Promise.all(["light", "dark"].map(async (colorScheme) => {
    for (const [name, s] of Object.entries(shots)) {
      if (wanted && !wanted.includes(name)) continue;
      const p = await browser.newPage({ viewport: { width: s.width, height: s.height }, deviceScaleFactor: 2, colorScheme, reducedMotion: "reduce" });
      await p.goto(at + (s.q ?? "")); await p.evaluate(() => document.fonts.ready); await p.waitForTimeout(600);
      await s.do?.(p); await p.mouse.move(2, 2); await p.waitForTimeout(700);
      const png = await (s.only ? s.only(p) : p).screenshot();
      const [webp, w, h] = await p.evaluate(async (b64) => {
        const i = new Image(); i.src = `data:image/png;base64,${b64}`; await i.decode();
        const c = Object.assign(document.createElement("canvas"), { width: i.width, height: i.height }); c.getContext("2d").drawImage(i, 0, 0);
        return [c.toDataURL("image/webp", 0.86).split(",")[1], i.width, i.height];
      }, png.toString("base64"));
      writeFileSync(`${root}site/shots/${name}-${colorScheme}.webp`, Buffer.from(webp, "base64"));
      console.log(name, colorScheme, w, h, Math.round(webp.length * 0.75 / 1024), "KB");
      await p.close();
    }
  }));
  if (!wanted || wanted.includes("card")) {
    const p = await browser.newPage({ viewport: { width: 1200, height: 630 }, colorScheme: "light" });
    await p.goto(new URL("card.html", import.meta.url).href); await p.evaluate(() => document.fonts.ready);
    await p.screenshot({ path: `${root}site/card-2.png` });
  }
} finally { await browser.close(); process.kill(-server.pid); }
