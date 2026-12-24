// The number on the taskbar button (app/src-tauri/icons/badge.png): ten pictures of 32 x 32 side by side, 1 to 9 and "9+".
// From app/, for its playwright and font: node ../scripts/badge.mjs (CHROMIUM=<path> uses a browser that is already there)
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(`${process.cwd()}/`)("playwright");
const font = readFileSync("node_modules/@fontsource-variable/figtree/files/figtree-latin-wght-normal.woff2").toString("base64");
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
const page = await browser.newPage({ viewport: { width: 320, height: 32 } });
await page.setContent(`<style>
  @font-face { font-family: F; font-weight: 300 900; src: url(data:font/woff2;base64,${font}); }
  body { margin: 0; display: flex; background: none; }
  b { width: 32px; height: 32px; border-radius: 50%; background: #f2b51d; color: #2b2105; display: grid; place-items: center; font: 800 25px/32px F; }
  b:last-child { font-size: 19px; letter-spacing: -1px; }
</style>${[..."123456789", "9+"].map((n) => `<b>${n}</b>`).join("")}`);
await page.evaluate(() => document.fonts.ready);
writeFileSync("src-tauri/icons/badge.png", await page.screenshot({ omitBackground: true }));
await browser.close();
