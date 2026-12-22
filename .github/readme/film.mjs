// Films the window for the README, from its made-up data: node .github/readme/film.mjs (after `npm run build` in app; needs ffmpeg).
// Nobody waits; then one turns yellow; a click and a 1 answer it; nobody waits again.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
const root = new URL("../..", import.meta.url).pathname, out = new URL(".", import.meta.url).pathname;
const { chromium } = createRequire(`${root}app/package.json`)("playwright");
const server = spawn("npx", ["vite", "preview", "--port", "4198", "--strictPort", "--host", "127.0.0.1"], { cwd: `${root}app`, stdio: "ignore", detached: true });
const W = 1200, H = 780, SHARP = 1.5;
// The film is taken in the size of the window; only the browser's own scale makes it sharper, not Playwright's.
const browser = await chromium.launch({ ...(process.env.CHROMIUM && { executablePath: process.env.CHROMIUM }), args: [`--force-device-scale-factor=${SHARP}`, `--window-size=${W},${H}`] });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
try {
  await wait(2000);
  await Promise.all(["light", "dark"].map(async (colorScheme) => {
    const p = await browser.newPage({ viewport: null, colorScheme });
    await p.addInitScript(() => localStorage.setItem("list-width", "290")); await p.goto("http://127.0.0.1:4198/?arranged"); await p.evaluate(() => document.fonts.ready);
    // The made-up sessions tell their state again every second, so it's changed where they keep it.
    await p.evaluate(() => { const r = window.say.rows.find((r) => r.name === "shopfront"), was = { ...r }; window.turn = (asks) => { for (const k of Object.keys(r)) delete r[k]; Object.assign(r, was, asks ? {} : { status: "working", question: undefined, activity: "Running npm test", doing: "Fixing the checkout page" }); window.say.sessions({}); }; });
    const calm = () => p.evaluate(() => window.turn(false)), asks = () => p.evaluate(() => window.turn(true));
    await calm(); await p.locator('nav button[aria-label^="footbridge"]').first().click(); await p.getByText("Found it.").waitFor();
    // A pointer, because a film doesn't show the real one.
    await p.evaluate(() => { const e = document.createElement("div"); e.id = "ptr"; e.innerHTML = '<svg width="26" height="30" viewBox="0 0 26 30"><path d="M3 2v21l5.6-5 3.7 8.4 4-1.8-3.7-8.2H20z" fill="#252722" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>'; e.style.cssText = "position:fixed;left:0;top:0;z-index:99999;pointer-events:none;transition:transform .7s cubic-bezier(.4,0,.2,1);transform:translate(760px,560px)"; document.body.append(e); });
    const move = async (l) => { const b = await l.boundingBox(); const x = b.x + b.width * .55, y = b.y + b.height * .6; await p.evaluate(([x, y]) => (document.querySelector("#ptr").style.transform = `translate(${x}px,${y}px)`), [x, y]); await wait(780); await p.mouse.move(x, y); await wait(120); await p.mouse.down(); await p.mouse.up(); };
    await wait(900);
    const dir = mkdtempSync(`${tmpdir()}/film-`), frames = [], cdp = await p.context().newCDPSession(p);
    cdp.on("Page.screencastFrame", (f) => { frames.push([f.metadata.timestamp, f.data]); cdp.send("Page.screencastFrameAck", { sessionId: f.sessionId }).catch(() => {}); });
    await cdp.send("Page.startScreencast", { format: "png", everyNthFrame: 1 });
    await wait(1900); await asks(); await wait(1700);
    const row = p.locator('nav button[aria-label^="shopfront"]').first(); await move(row);
    const yes = p.getByRole("button", { name: /Yes$/ }).first(); await yes.waitFor(); await wait(1700);
    await move(yes); await wait(250); await calm(); await wait(1500);
    await move(p.locator('nav button[aria-label^="footbridge"]').first()); await wait(500);
    await p.evaluate(() => (document.querySelector("#ptr").style.transform = "translate(760px,560px)")); await wait(1300);
    await cdp.send("Page.stopScreencast");
    // At most 15 pictures a second, each as long as it was on the screen.
    const kept = frames.filter(([t], i, a) => i === 0 || Math.floor((t - a[0][0]) * 15) > Math.floor((a[i - 1][0] - a[0][0]) * 15)); let list = "";
    kept.forEach(([t, data], i) => { writeFileSync(`${dir}/${i}.png`, Buffer.from(data, "base64")); list += `file '${dir}/${i}.png'\nduration ${((kept[i + 1]?.[0] ?? t + .5) - t).toFixed(3)}\n`; });
    writeFileSync(`${dir}/list`, list); writeFileSync(`${dir}/names`, kept.length + "");
    execFileSync("ffmpeg", ["-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", `${dir}/list`, "-vf", "fps=15", "-c:v", "libwebp_anim", "-quality", "78", "-compression_level", "5", "-loop", "0", `${out}window-${colorScheme}.webp`]);
    console.log(colorScheme, frames.length, "->", kept.length, "pictures,", (kept.at(-1)[0] - kept[0][0]).toFixed(1), "s,", Math.round(statSync(`${out}window-${colorScheme}.webp`).size / 1024), "KB", process.env.KEEP ? dir : "");
    if (!process.env.KEEP) rmSync(dir, { recursive: true });
    await p.close();
  }));
} finally { await browser.close(); process.kill(-server.pid); }
