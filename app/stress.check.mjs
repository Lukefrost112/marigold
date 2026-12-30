// Tries to break the page: huge and hostile conversations, fast switching, odd orders of events.
// Run: npm run build && npm run stress (CHROMIUM=<path> uses a browser that is already there)
import assert from "node:assert/strict";
import { mkdirSync } from "node:fs";
import { AsyncLocalStorage } from "node:async_hooks";
import { chromium } from "playwright";
import { preview } from "vite";

mkdirSync("shots", { recursive: true });
const server = await preview({ preview: { port: 4198, host: "127.0.0.1" } });
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM, args: ["--js-flags=--expose-gc", "--enable-precise-memory-info"] });
let bad = 0;
// Side by side, but each one's lines together.
const said = new AsyncLocalStorage();
const ok = (c, m) => (said.getStore().push(`${c ? "  ok  " : "  BAD "} ${m}`), c || bad++);
const open = async (o = {}) => {
  const page = await browser.newPage({ viewport: { width: 1280, height: 820 }, ...o });
  page.problems = [];
  page.on("pageerror", (e) => page.problems.push("threw: " + e.message));
  // "GPU stall due to ReadPixels" is said by the drawing in software that a browser without a graphics card has.
  page.on("console", (m) => ["error", "warning"].includes(m.type()) && !m.text().includes("GL Driver Message") && page.problems.push(m.text()));
  await page.goto("http://127.0.0.1:4198/");
  await page.locator("nav button", { hasText: "footbridge" }).click();
  await page.getByText("Found it.").waitFor();
  return page;
};
const you = (text) => ({ kind: "you", text, cut: false, from: null });
const reply = (text) => ({ kind: "reply", text, cut: false });
const tool = (id, name = "Bash", more = {}) => ({ kind: "tool", id, name, summary: `${name} ${id}`, detail: { text: "cmd " + id, cut: false }, files: [], made: null, result: { text: { text: "ok", cut: false }, error: false, images: 0 }, ...more });
const say = (page, items, from = 0, more = {}) => page.evaluate(([items, from, more]) => window.say.chat({ session: "footbridge", update: { from, items, earlier: false }, ...more }), [items, from, more]);
/** Time until the page has drawn what `f` did. */
const took = (page, f, arg) => page.evaluate(async ([src, arg]) => { const t = performance.now(); (0, eval)(src)(arg); await new Promise((r) => requestAnimationFrame(() => setTimeout(r))); return Math.round(performance.now() - t); }, ["(" + f + ")", arg]);
const bottomGap = (page) => page.evaluate(() => { const e = document.querySelector("[role=log]"); return Math.round(e.scrollHeight - e.scrollTop - e.clientHeight); });

const tests = {
  async huge() {
    const page = await open();
    const items = [];
    for (let i = 0; i < 1500; i++) items.push(you(`question ${i}`), tool(`a${i}`), tool(`b${i}`, "Edit", { files: [`/p/f${i % 70}.rs`] }), reply(`Answer ${i} with **bold**, \`src/f${i}.rs\` and a list:\n\n- one\n- two\n\n\`\`\`rust\nfn f${i}() -> u32 { ${i} }\n\`\`\``));
    const t = await took(page, (items) => window.say.chat({ session: "footbridge", update: { from: 0, items, earlier: true } }), items);
    ok(t < 700, `6000 items drawn in ${t} ms`);
    ok((await bottomGap(page)) < 5, "starts at the end");
    // Something is written 200 times at the end, as while Claude works.
    const words = () => page.evaluate(async (n) => { const all = []; for (let i = 0; i < 200; i++) { const t = performance.now(); window.say.chat({ session: "footbridge", update: { from: n, items: [{ kind: "reply", text: "word ".repeat(i + 1), cut: false }], earlier: true } }); await new Promise((r) => requestAnimationFrame(() => setTimeout(r))); all.push(performance.now() - t); } all.sort((a, b) => b - a); return [Math.round(all[0]), Math.round(all[100])]; }, items.length);
    const s = await words();
    ok(s[1] < 40 && s[0] < 150, `one more word: usually ${s[1]} ms, worst ${s[0]} ms`);
    await page.getByRole("button", { name: /^Files/ }).click();
    await page.getByRole("region", { name: "Changed files" }).waitFor();
    const s2 = await words();
    ok(s2[1] < 40 && s2[0] < 150, `and with all 1500 changes open beside it: usually ${s2[1]} ms, worst ${s2[0]} ms`);
    await page.getByRole("region", { name: "Beside the chat" }).getByRole("button", { name: "Close" }).click();
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    const g = await bottomGap(page); ok(g < 5, `followed the end all along: ${g}`);
    // Reading further up: nothing may move the text under the reader.
    await page.locator("[role=log]").hover(); await page.mouse.wheel(0, -3000); await page.waitForTimeout(250);
    const seen = () => page.evaluate(() => { const b = document.querySelector("[role=log]").getBoundingClientRect(); const e = [...document.querySelectorAll(".turn")].find((e) => e.getBoundingClientRect().bottom > b.y + 200); return [e.textContent.slice(0, 60), Math.round(e.getBoundingClientRect().top)]; });
    const a = await seen(); await say(page, [reply("new ".repeat(500))], items.length); await page.waitForTimeout(150); const b = await seen();
    ok(a[0] === b[0] && Math.abs(a[1] - b[1]) < 2, `reading up, the text stays put: ${a} / ${b}`);
    await page.getByRole("button", { name: "Latest" }).click(); await page.waitForTimeout(500); /* what comes in rises by 8 px */ ok((await bottomGap(page)) < 5, "Latest goes to the end");
    let n = 0; for (; n < 80; n++) { await page.mouse.wheel(0, -2500); await page.waitForTimeout(30); if (await page.getByText("Earlier messages aren").count()) break; }
    const drawn = await page.locator(".turn").count(); ok(drawn > 300, `scrolling up draws more: ${drawn} pieces`);
    ok(!page.problems.length, "nothing complained: " + page.problems.slice(0, 2));
    await page.close();
  },
  async text() {
    const page = await open();
    const long = "x".repeat(5000);
    const items = [
      you(long), you("مرحبا كيف حالك؟ شغل cargo test من فضلك"), reply("# عنوان\n\nهذا نص عربي مع `code/x.rs` داخله.\n\n1. أول\n2. ثان"),
      reply(`<img src=x onerror="window.hacked=1"><script>window.hacked=1</script> [js](javascript:window.hacked=1) [data](data:text/html,x) ![pic](https://example.com/track.png)`),
      reply(`| ${Array.from({ length: 30 }, (_, i) => "column " + i).join(" | ")} |\n|${"---|".repeat(30)}\n| ${Array.from({ length: 30 }, () => "value").join(" | ")} |`),
      reply("```\n" + "y".repeat(3000) + "\n```"), reply("```mermaid\ngraph TD\n```\n\n```" + "weird lang {1,2}\nx\n```"), reply("> ".repeat(60) + "deep"), reply("- ".repeat(40) + "deep list"),
      reply("**unclosed and `open"), reply(""), you(""), tool("", "", { summary: "" }), tool("", "", { summary: "" }), tool("z", "mcp__a__b", { result: null, summary: "" }), tool("q", "Bash", { summary: long, detail: { text: long, cut: true }, result: { text: { text: "\u0000\u001b[31m" + long, cut: true }, error: true, images: 2 } }),
      { kind: "note", text: long }, reply("- [ ] todo\n- [x] done\n\nH~2~O https://example.com/auto and a@b.co\n\n[^1]: note"), you("```\nnot markdown\n```\n# nor this"),
    ];
    await say(page, items); await page.waitForTimeout(200);
    for (const width of [520, 900, 1280]) {
      await page.setViewportSize({ width, height: 820 }); await page.waitForTimeout(120);
      const over = await page.evaluate(() => { const b = document.querySelector("[role=log]"); return [document.documentElement.scrollWidth - innerWidth, b.scrollWidth - b.clientWidth]; });
      ok(over[0] <= 0 && over[1] <= 0, `nothing sticks out at ${width}: ${over}`);
    }
    ok(!(await page.evaluate(() => window.hacked)), "text from a chat never runs");
    ok(await page.locator("[role=log] img, [role=log] script, [role=log] a[href^='javascript']").count() === 0, "no foreign pictures, scripts or script links");
    ok(!page.problems.some((p) => /threw|same key/.test(p)), "nothing complained: " + page.problems.slice(0, 2));
    await page.evaluate(() => document.querySelector("[role=log]").scrollTo(0, 0)); await page.waitForTimeout(150); await page.screenshot({ path: "shots/stress-text.png" });
    const t = await took(page, () => window.say.chat({ session: "footbridge", update: { from: 0, items: [{ kind: "reply", text: "a *b* `c` [d](e) ".repeat(940), cut: false }], earlier: false } }));
    ok(t < 300, `the longest reply there is (16,000 characters, all of it marked up) in ${t} ms`);
    await page.close();
  },
  async files() {
    const page = await open();
    const real = "## Part\n\nSome *text* with `code` and a [link](x.md).\n\n- one\n- two\n\n```rust\nfn f() -> u32 { 1 }\n```\n\n";
    const texts = { "readme.md": real.repeat(400), "big.md": real.repeat(9000), "one-line.md": "a *b* `c` [d](e) ".repeat(20000), "min.js": "var a=1;".repeat(120000), "long.rs": "fn f() {}\n".repeat(90000) };
    await page.evaluate((t) => Object.assign(window.say.files, t), texts);
    const names = Object.keys(texts);
    await say(page, [reply(names.map((n) => `\`/p/${n}\``).join(" "))]);
    for (const n of names) {
      // The best of three: what else this computer does only ever adds time.
      const once = () => page.evaluate(async (n) => { const t = performance.now(); [...document.querySelectorAll("[role=log] button")].find((b) => b.textContent === "/p/" + n).click(); while (![...document.querySelectorAll("section[aria-label='Beside the chat'] [role=region]")].some((e) => e.ariaLabel.startsWith(n))) await new Promise((r) => setTimeout(r, 5)); await new Promise((r) => requestAnimationFrame(() => setTimeout(r))); return Math.round(performance.now() - t); }, n);
      let t = await once();
      for (let k = 0; k < 2 && t >= 900; k++) { await page.getByRole("region", { name: "Beside the chat" }).getByRole("button", { name: "Close" }).click(); t = Math.min(t, await once()); }
      ok(t < 900, `${n} (${Math.round(texts[n].length / 1024)} KB) shows in ${t} ms`);
    }
    await page.close();
  },
  async order() {
    const page = await open();
    const names = ["shopfront", "footbridge", "notes", "research", "old-run"];
    await page.evaluate(async (names) => { const b = [...document.querySelectorAll("nav button")]; for (let i = 0; i < 300; i++) { const n = names[(i * 7) % 5]; b.find((x) => x.textContent.includes(n)).click(); if (i % 9 === 0) await new Promise((r) => setTimeout(r, i % 4 * 4)); } b.find((x) => x.textContent.includes("notes")).click(); }, names);
    await page.waitForTimeout(300);
    ok(await page.getByRole("heading", { level: 1 }).textContent() === "notes" && await page.locator(".turn").count() > 2, "300 fast switches end in the right chat");
    ok(await page.getByRole("region", { name: /needs you/ }).count() === 0, "and with nobody else's question");
    const before = await page.locator("[role=log]").textContent();
    await page.evaluate(() => { window.say.chat({ session: "shopfront", generation: 1, update: { from: 0, items: [{ kind: "reply", text: "STALE", cut: false }], earlier: false } }); window.say.question({ session: "shopfront", question: { text: "STALE?", choices: [], pointer: 0, anchor: "" } }); });
    await page.waitForTimeout(80); ok(await page.locator("[role=log]").textContent() === before, "late news of another chat changes nothing");
    await page.evaluate(() => window.say.chat({ session: "notes", update: { from: 9999, items: [{ kind: "reply", text: "far", cut: false }], earlier: false } })); await page.waitForTimeout(150); ok(await page.getByText("far", { exact: true }).count() === 0 && (await page.evaluate(() => window.turned.at(-1))) === "notes nothing" && await page.getByText("Found it.").count() === 1, "after an update that doesn't fit, all of the chat is asked for again");
    await page.evaluate(() => window.say.chat({ session: "notes", update: { from: 0, items: [], earlier: false } })); await page.waitForTimeout(50); ok(await page.locator(".turn").count() === 0, "an emptied chat (/clear) is empty"); await page.screenshot({ path: "shots/stress-cleared.png" });
    // The keeper goes away and comes back; sessions vanish, are renamed, and many.
    await page.evaluate(() => window.say.chat({ session: "notes", update: { from: 0, items: ["a", "b", "c"].map((text) => ({ kind: "reply", text, cut: false })), earlier: false } }));
    await page.evaluate(() => window.say.sessions({ rows: [], error: "can't connect to the keeper: connection refused" })); await page.getByText("Can't reach your sessions").waitFor(); await page.screenshot({ path: "shots/stress-keeper.png" });
    await page.evaluate(() => window.say.sessions({})); await page.locator("nav button", { hasText: "notes" }).waitFor(); ok(await page.getByRole("heading", { level: 1 }).textContent() === "notes", "back in the same chat when the keeper returns"); await page.waitForTimeout(100); ok(await page.locator(".turn").count() > 2, "with its text");
    await page.evaluate(() => window.say.sessions({ rows: [] })); await page.getByText("notes is not in the list any more").waitFor(); ok(true, "no sessions");
    await page.evaluate(() => window.say.sessions({ rows: Array.from({ length: 120 }, (_, i) => ({ ...window.say.rows[i % 5], name: i === 3 ? "a-session-with-a-very-long-name-that-never-seems-to-end-".repeat(3) : i === 4 ? "جلسة عربية" : `s${i}`, cwd: "/home/me/" + "deep/".repeat(i % 30), activity: i % 3 ? "" : "word ".repeat(60) })) }));
    await page.waitForTimeout(150); ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.querySelector("nav").scrollWidth <= document.querySelector("nav").clientWidth), "120 sessions, long names: nothing sticks out"); await page.locator("nav button", { hasText: "a-session-with" }).click(); await page.waitForTimeout(100); await page.screenshot({ path: "shots/stress-many.png" });
    ok(!page.problems.some((p) => /threw|same key/.test(p)), "nothing complained: " + page.problems.slice(0, 2));
    await page.close();
  },
  async questions() {
    const page = await open();
    const ask = (q) => page.evaluate((q) => { window.say.sessions({ rows: window.say.rows.map((r) => r.name === "footbridge" ? { ...r, status: "waiting", activity: "Allow?" } : r) }); window.say.question({ session: "footbridge", question: q }); }, q);
    await page.getByRole("textbox").fill("a half-written thought");
    await ask({ text: "Same twice?\n" + "long ".repeat(800), choices: [{ key: "1", label: "Yes", detail: "" }, { key: "1", label: "Yes", detail: "" }, { key: "", label: "x".repeat(400), detail: "y".repeat(400) }, ...Array.from({ length: 12 }, (_, i) => ({ key: "" + i, label: "Option " + i, detail: "" }))], pointer: 99, anchor: "a" });
    const box = page.getByRole("region", { name: "footbridge needs you" }); await box.waitFor(); await page.waitForTimeout(300);
    ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), "odd question fits"); await page.screenshot({ path: "shots/stress-question.png" });
    const c0 = await page.evaluate(() => window.calls.length); await box.getByRole("button", { name: "Option 3" }).dblclick(); const c = await page.evaluate((n) => window.calls.slice(n).filter((x) => x.startsWith("answer")), c0); ok(c.length === 1, `a double click answers once: ${c}`);
    await ask(null); await page.getByText("its choices can't be read here").waitFor(); ok(true, "a question that can't be read says so");
    ok(await page.getByRole("textbox").inputValue() === "a half-written thought", "the draft is still there");
    await page.keyboard.press("Enter"); ok(!(await page.evaluate(() => window.calls)).some((x) => x.startsWith("send")), "Enter does not send over a question");
    await page.close();
  },
  async composer() {
    const page = await open();
    const box = page.getByRole("textbox"); const sent = () => page.evaluate(() => window.calls.filter((x) => x.startsWith("send")));
    await box.fill("   \n "); await page.keyboard.press("Enter"); ok((await sent()).length === 0, "blank is not sent");
    await box.fill("once"); await page.evaluate(() => { const t = document.querySelector("textarea"); for (let i = 0; i < 10; i++) t.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); }); await page.waitForTimeout(80); ok((await sent()).length === 1, `ten fast Enters send once (${(await sent()).length})`);
    const big = "line\n".repeat(5000); const t = await took(page, (v) => { const e = document.querySelector("textarea"); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(e, v); e.dispatchEvent(new Event("input", { bubbles: true })); }, big); ok(t < 400, `5000 pasted lines in ${t} ms`); ok((await box.boundingBox()).height <= 242, "the box stops growing");
    await page.locator("nav button", { hasText: "notes" }).click(); ok(await page.getByRole("textbox").inputValue() === "", "each chat has its own draft"); await page.locator("nav button", { hasText: "footbridge" }).click(); ok((await page.getByRole("textbox").inputValue()).length === big.length, "and keeps it");
    await page.close();
  },
  async gone() {
    const page = await open();
    const box = page.getByRole("textbox"); const rows = (f) => page.evaluate((f) => window.say.sessions({ rows: (0, eval)(f)(window.say.rows) }), f);
    const sent = () => page.evaluate(() => window.calls.filter((x) => x.startsWith("send")));
    // Renamed while you type: the rest of the sentence goes nowhere else.
    await box.fill("for footbridge only"); await rows("(r) => r.filter((x) => x.name !== 'footbridge')");
    await page.getByText("footbridge is not in the list any more").waitFor(); await page.keyboard.type(" and more"); await page.keyboard.press("Enter");
    ok((await sent()).length === 0 && await box.count() === 0, "a session that goes away takes nobody else's place"); ok(await page.getByText("for footbridge only").count() === 1, "what you typed is still shown"); await page.screenshot({ path: "shots/stress-gone.png" });
    await rows("(r) => r"); await box.waitFor(); ok(await box.inputValue() === "for footbridge only", "and is back when the session is");
    // Switching away while it is being sent.
    await box.fill("slow one"); await page.keyboard.press("Enter"); await page.locator("nav button", { hasText: "notes" }).click(); await page.locator("nav button", { hasText: "footbridge" }).click(); await page.keyboard.press("Enter");
    await page.waitForTimeout(600); ok((await sent()).filter((x) => x.includes("slow one")).length === 1 && await box.inputValue() === "", "sent once, and the box is empty after a switch");
    await box.fill("slow fail"); await page.keyboard.press("Enter"); await page.locator("nav button", { hasText: "notes" }).click(); await page.getByText("footbridge did not get your message").waitFor(); ok(await box.inputValue() === "", "a failure names its own session");
    await page.locator("nav button", { hasText: "footbridge" }).click(); ok(await box.inputValue() === "slow fail", "and keeps the text there");
    await box.fill("slow two"); await page.keyboard.press("Enter"); await page.keyboard.type(" more"); await page.waitForTimeout(600); ok(await box.inputValue() === " more", "typed while sending: that stays");
    await page.reload(); await box.waitFor(); ok(await box.inputValue() === " more", "a draft outlives a reload");
    // One reply that can't be drawn is shown as plain text, next to the others.
    for (const deep of ["> ".repeat(6000) + "deep", "- ".repeat(3000) + "deep"]) { await say(page, [reply(deep), reply("still **here**")]); await page.getByText("here", { exact: true }).waitFor(); }
    ok(await page.locator("nav button").count() > 3, "thousands of nested quotes leave the window standing");
    // Arabic keyboard layout.
    const press = (key, code) => page.evaluate(([key, code]) => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, code, ctrlKey: true, bubbles: true, cancelable: true })), [key, code]);
    await press("ن", "KeyK"); await page.getByRole("dialog").waitFor(); ok(true, "Ctrl+K on an Arabic layout"); await page.keyboard.press("Escape"); ok(await press("ق", "KeyR") === false, "and Ctrl+R does not reload");
    await page.close();
  },
  async beside() {
    const page = await open(); await page.clock.install();
    const calls = (w) => page.evaluate((w) => window.calls.filter((x) => x.startsWith(w)), w);
    const show = async (name) => { await say(page, [reply("See `/p/" + name + "`.")]); await page.locator("[role=log] button", { hasText: name }).click(); };
    // A link in a shown page is asked about first.
    await show("links.html"); const inside = page.frameLocator("iframe"); await inside.getByText("web").click();
    const bar = page.getByRole("group", { name: "Open a link" }); await bar.waitFor(); ok((await calls("open")).length === 0 && (await bar.textContent()).includes("https://example.com/?what=it-read"), "a page's link shows its whole address first"); ok(await page.evaluate(() => document.activeElement.textContent) === "Cancel", "with Cancel in focus"); await page.evaluate(() => Promise.all(document.getAnimations().filter((a) => a.effect.getTiming().iterations !== Infinity).map((a) => a.finished))); await page.screenshot({ path: "shots/stress-link.png" });
    await page.keyboard.press("Escape"); ok(await bar.count() === 0 && (await calls("open")).length === 0 && await page.locator("iframe").count() === 1, "Escape refuses the link, and only that"); ok(await page.evaluate(() => document.activeElement.tagName) === "IFRAME", "and you are back in the page");
    await page.clock.runFor(1100); await inside.getByText("web").click(); await bar.getByRole("button", { name: "Open" }).click(); ok((await calls("open")).length === 1, "Open opens it"); await page.clock.runFor(1100); await inside.getByText("file").click(); await page.clock.runFor(100); ok(await bar.count() === 0, "a file: link is not even asked about");
    // The divider moves over the page without losing the pointer to it.
    const d = await page.locator(".divider").last().boundingBox(); const x = d.x + d.width / 2; await page.mouse.move(x, 400); await page.mouse.down(); ok(await page.evaluate(() => getComputedStyle(document.querySelector("iframe")).pointerEvents) === "none", "the page lets a held divider through");
    await page.mouse.move(x + 120, 400); await page.mouse.up(); ok(Math.abs((await page.locator(".divider").last().boundingBox()).x - d.x - 120) < 4, "one fast move drags it all the way"); ok(await page.evaluate(() => getComputedStyle(document.querySelector("iframe")).pointerEvents) === "auto", "and the page can be used again");
    // Gone, then back.
    const kept = await page.evaluate(() => { const t = window.say.files["links.html"]; delete window.say.files["links.html"]; return t; }); await page.clock.runFor(3000); await page.getByText("links.html is gone").waitFor(); const n = (await calls("show")).length; await page.clock.runFor(60_000); ok((await calls("show")).length - n <= 1, "a missing file is not read over and over");
    await page.evaluate((t) => { window.say.files["links.html"] = t; }, kept); await page.clock.runFor(3000); await page.locator("iframe").waitFor(); ok(true, "a file that comes back is shown again"); await page.keyboard.press("Control+.");
    // Your terminals.
    const key = page.locator(".xterm-helper-textarea"); const go = (name) => page.locator("nav button", { hasText: name }).click();
    await page.keyboard.press("Control+`"); await key.waitFor(); await page.clock.runFor(200); await page.keyboard.type("ls"); await page.keyboard.press("Control+d"); await page.clock.runFor(200); const t = (await calls("type")).length; await page.keyboard.type("rm it"); await page.clock.runFor(200);
    ok((await calls("type")).length === t, "keys after the shell has ended go nowhere"); await page.getByRole("button", { name: "Start again" }).click(); await page.clock.runFor(300); ok(!(await calls("type")).slice(t).length, "nor into the next one");
    await key.focus(); await page.keyboard.type("make"); await go("notes"); await page.clock.runFor(300); const c = (await calls("close")).length; await go("old-run"); await page.clock.runFor(61_000); ok((await calls("close")).length === c + 1, "a terminal you only looked at is closed after a minute, a used one is not");
    await page.evaluate(() => window.say.sessions({ rows: window.say.rows.filter((r) => r.name !== "footbridge") })); await page.clock.runFor(100); const left = page.getByRole("tab", { name: "Terminal in footbridge" }); await left.waitFor(); await left.click(); await page.clock.runFor(200); ok((await page.locator(".xterm-rows, .xterm-screen").count()) > 0, "a used terminal of a session that is gone keeps a tab"); await page.screenshot({ path: "shots/stress-left.png" });
    await key.focus(); await page.keyboard.press("Control+d"); await page.clock.runFor(200); ok(await left.count() === 0 || await page.getByText("The shell has ended").count() > 0, "and goes when you end it");
    ok(!page.problems.some((p) => /threw|same key/.test(p)), "nothing complained: " + page.problems.slice(0, 2));
    await page.close();
  },
  async arabic() {
    const page = await open();
    const items = Array.from({ length: 1500 }, (_, i) => [you(`سؤال ${i} عن solver.rs`), tool(`a${i}`), tool(`b${i}`, "Edit", { files: [`/p/ملف ${i % 70}.rs`] }), reply(`إجابة ${i} فيها **نص مهم** و\`src/f${i}.rs\`:\n\n- أول\n- ثان\n\n| الاسم | القيمة |\n|---|---|\n| طول | ${i} |`)]).flat();
    const t = await took(page, (items) => window.say.chat({ session: "footbridge", update: { from: 0, items, earlier: true } }), items);
    ok(t < 900, `6000 Arabic items drawn in ${t} ms`);
    ok((await bottomGap(page)) < 5, "starts at the end");
    await page.keyboard.press("Control+`"); await page.locator(".xterm-helper-textarea").waitFor();
    // A screen full of Arabic in the terminal, then single letters: those once filled the line with rubbish.
    await page.locator(".xterm-helper-textarea").focus();
    const line = await took(page, () => {}, 0); await page.keyboard.insertText("اكتب echo \"مرحبا بالعالم\" 12 ".repeat(150));
    const drew = await page.evaluate(async () => { let worst = 0; for (let i = 0; i < 30; i++) { const t = performance.now(); await new Promise((r) => requestAnimationFrame(r)); worst = Math.max(worst, performance.now() - t); } return Math.round(worst); });
    ok(drew < 120, `Arabic in the terminal: worst frame ${drew} ms (idle ${line} ms)`);
    // Names that try to turn the line around them.
    const trick = "\u202egpj.exe\u2066\u202b", name = "مشروع " + trick;
    await page.evaluate((name) => window.say.sessions({ rows: [...window.say.rows.slice(0, 3), { ...window.say.rows[3], name }] }), name);
    await page.locator("nav button").last().click(); await page.waitForTimeout(150);
    for (const width of [520, 900, 1280]) { await page.setViewportSize({ width, height: 700 }); await page.waitForTimeout(60); const over = await page.evaluate(() => [document.documentElement.scrollWidth - innerWidth, ...[...document.querySelectorAll("nav, main, #chat, #side")].map((e) => Math.max(0, Math.round(-e.getBoundingClientRect().x), Math.round(e.getBoundingClientRect().right - innerWidth)))]); ok(over.every((n) => n <= 0), `Arabic names at ${width}: nothing sticks out ${over}`); }
    ok(!page.problems.length, "nothing complained: " + page.problems.slice(0, 2));
    await page.close();
  },
  async leak() {
    const page = await open();
    const heap = () => page.evaluate(() => (gc(), gc(), Math.round(performance.memory.usedJSHeapSize / 1e6)));
    const items = Array.from({ length: 400 }, (_, i) => (i % 2 ? reply("text ".repeat(200)) : tool("t" + i)));
    const go = async (n) => { for (let i = 0; i < n; i++) { await page.evaluate(([items, i]) => { [...document.querySelectorAll("nav button")].find((x) => x.textContent.includes(i % 2 ? "notes" : "footbridge")).click(); return new Promise((r) => setTimeout(() => { window.say.chat({ session: i % 2 ? "notes" : "footbridge", update: { from: 0, items, earlier: false } }); setTimeout(r, 15); }, 15)); }, [items, i]); } };
    await go(20); const a = await heap(); await go(100); const b = await heap(); await go(100); const c = await heap(); await go(100); const d = await heap();
    const cdp = await page.context().newCDPSession(page); said.getStore().push("       " + JSON.stringify(await cdp.send("Memory.getDOMCounters")));
    ok(d - b < 8, `300 more switches: ${[a, b, c, d].join(" → ")} MB`);
    await page.close();
  },
};
const only = process.argv[2];
try {
  const run = async ([name, f]) => said.run([name], async () => {
    const t = Date.now();
    await f().catch((e) => ok(false, e.message.split("\n").slice(0, 4).join(" ")));
    console.log(said.getStore().join("\n") + `\n        ${((Date.now() - t) / 1000).toFixed(1)} s`);
  });
  // Those that measure time have the computer for themselves.
  const alone = ["huge", "files"], all = Object.entries(tests).filter(([name]) => !only || only === name);
  for (const t of all.filter(([name]) => alone.includes(name))) await run(t);
  const rest = all.filter(([name]) => !alone.includes(name));
  await Promise.all(Array.from({ length: 4 }, async () => { for (let t; (t = rest.shift()); ) await run(t); }));
} finally {
  await browser.close();
  await server.close();
}
console.log(bad ? `${bad} broke` : "nothing broke");
process.exit(bad ? 1 : 0);
