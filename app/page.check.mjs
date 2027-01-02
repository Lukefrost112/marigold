// Drives the page in headless Chromium with the fake sessions, and takes screenshots.
// Run: npm run build && npm run check (CHROMIUM=<path> uses a browser that is already there)
import assert from "node:assert/strict";
import { mkdirSync } from "node:fs";
import { availableParallelism } from "node:os";
import { chromium } from "playwright";
import { preview } from "vite";

mkdirSync("shots", { recursive: true });
const server = await preview({ preview: { port: Number(process.env.PORT ?? 4199), host: "127.0.0.1" } });
/** How far the drawn caret is from the end of what is written in a field of one line. */
const caretOff = (page) => page.evaluate(() => {
  const i = document.activeElement, css = getComputedStyle(i), m = document.createElement("canvas").getContext("2d"), r = i.getBoundingClientRect(), z = r.width / i.offsetWidth;
  m.font = css.font;
  return document.querySelector(".caret").getBoundingClientRect().left - (r.left + (parseFloat(css.borderLeftWidth) + parseFloat(css.paddingLeft) + m.measureText(i.value).width) * z);
});
const at = `http://127.0.0.1:${process.env.PORT ?? 4199}/`;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
// Ten seconds is long for a page on this machine: what isn't there by then won't come.
const newPage = browser.newPage.bind(browser);
browser.newPage = async (o) => { const p = await newPage(o); p.setDefaultTimeout(10_000); return p; };
try {
  // Parts that need nothing of each other run side by side, a few at a time. PART=motion,runs: only those.
  const only = process.env.PART?.split(",");
  const problems = [];
  const parts = (process.env.THEME ?? "dark,light").split(",").flatMap((colorScheme) => [
    ["remote", async () => {
      // The owner's side: Settings > Remote, and the line at the bottom of the sidebar.
      const o = await browser.newPage({ colorScheme, viewport: { width: 1400, height: 900 } });
      o.on("pageerror", (x) => problems.push(String(x)));
      const calls = (p) => p.evaluate(() => window.calls ?? []);
      await o.goto(`${at}?knock`);
      await o.evaluate(() => (document.documentElement.style.zoom = "0.9"));
      assert.equal(await o.locator(".here").count(), 0, "nothing about sharing while it is off");
      await o.locator("nav button.row").first().waitFor();
      await o.keyboard.press("Control+,");
      await o.getByRole("button", { name: "Remote", exact: true }).click();
      const sharing = o.getByRole("switch", { name: "Share my sessions" });
      await sharing.waitFor();
      assert.equal(await sharing.getAttribute("aria-checked"), "false");
      await o.screenshot({ path: `shots/remote-off-${colorScheme}.png` });
      await sharing.click();
      await o.getByText("nuji kinu pika hive").waitFor();
      await o.screenshot({ path: `shots/remote-knock-${colorScheme}.png` });
      const letIn = o.getByRole("button", { name: "Let them in" });
      assert(await letIn.isDisabled(), "a guest has a name");
      await o.getByLabel("Their name").fill("Sam");
      await letIn.click();
      await o.getByText("Here now, in footbridge").waitFor();
      // A session that runs things without asking is shared only after a second yes.
      await o.getByRole("button", { name: "footbridge: Not shared" }).click();
      await o.waitForTimeout(400);
      await o.screenshot({ path: `shots/remote-levels-${colorScheme}.png` });
      await o.getByRole("menuitemradio", { name: /^Can write/ }).click();
      const sure = o.getByRole("alertdialog");
      await sure.waitFor();
      assert(!(await calls(o)).some((c) => c.includes('"give"')), "nothing is given before the yes");
      await o.screenshot({ path: `shots/remote-sure-${colorScheme}.png` });
      await sure.getByRole("button", { name: "Cancel" }).click();
      await o.getByRole("button", { name: "footbridge: Not shared" }).click();
      await o.getByRole("menuitemradio", { name: /^Can work in it/ }).click();
      await sure.getByRole("button", { name: "Share it anyway" }).click();
      await o.getByRole("button", { name: "footbridge: Can work in it" }).waitFor();
      await o.getByRole("button", { name: "research: Not shared" }).click();
      await o.getByRole("menuitemradio", { name: /^Always private/ }).click();
      await o.getByRole("button", { name: "research: Always private" }).waitFor();
      // From private back to shared, with the warning in between: it is shared, and no longer private.
      await o.getByRole("button", { name: "footbridge: Can work in it" }).click();
      await o.getByRole("menuitemradio", { name: /^Always private/ }).click();
      await o.getByRole("button", { name: "footbridge: Always private" }).click();
      await o.getByRole("menuitemradio", { name: /^Can work in it/ }).click();
      await sure.getByRole("button", { name: "Share it anyway" }).click();
      await o.getByRole("button", { name: "footbridge: Can work in it" }).waitFor();
      await o.screenshot({ path: `shots/remote-on-${colorScheme}.png` });
      await o.keyboard.press("Escape");
      await o.locator(".here").getByText("Sam is in footbridge").waitFor();
      await o.screenshot({ path: `shots/remote-here-${colorScheme}.png` });
      await o.locator(".here").getByRole("button", { name: "Cut off" }).click();
      await o.locator(".here").waitFor({ state: "detached" });
      assert((await calls(o)).includes('remote {"do":"off"}'));
      await o.close();

      // What waits for the owner, later sessions of a project, limits, and full control with its hours.
      const w = await browser.newPage({ colorScheme, viewport: { width: 1200, height: 1500 } });
      w.on("pageerror", (x) => problems.push(String(x)));
      await w.goto(`${at}?shares&kept`);
      await w.evaluate(() => (document.documentElement.style.zoom = "0.9"));
      await w.locator(".here[data-wants]").getByText("Sam asks for more").waitFor();
      await w.locator(".here").getByRole("button", { name: "Cut off" }).waitFor();
      await w.keyboard.press("Control+,");
      await w.getByRole("button", { name: "Remote", exact: true }).click();
      await w.getByText("npm publish").waitFor();
      const more = w.getByRole("group", { name: "Sam asks for more in research" });
      await more.scrollIntoViewIfNeeded();
      await w.screenshot({ path: `shots/remote-wish-${colorScheme}.png` });
      await more.getByRole("button", { name: "Allow" }).click();
      await more.waitFor({ state: "detached" });
      await w.getByRole("button", { name: "research: Can write" }).waitFor();
      await w.getByRole("button", { name: "Bridges: Not shared" }).click();
      await w.getByRole("menuitemradio", { name: /^Can read/ }).click();
      const later = w.getByRole("switch", { name: "Bridges: New sessions are shared too" });
      assert.equal(await later.getAttribute("aria-checked"), "false", "one that comes later is not shared by itself");
      await w.screenshot({ path: `shots/remote-kept-${colorScheme}.png` });
      await later.click();
      await w.getByRole("switch", { name: "They see your limits" }).click();
      await w.getByRole("button", { name: "Done", exact: true }).click();
      await w.getByText("npm publish").waitFor({ state: "detached" });
      await w.getByRole("radio", { name: "Go on, keep the question" }).click();
      await w.getByText("Nothing is allowed by itself.").waitFor();
      // Everything they were allowed goes with them: one press alone does it not.
      await w.getByRole("button", { name: "Remove", exact: true }).click();
      await w.getByRole("alertdialog").getByText("They are cut off").waitFor();
      assert(!(await calls(w)).some((c) => c.includes('"forget"')), "asked first");
      await w.getByRole("alertdialog").getByRole("button", { name: "Cancel" }).click();
      await w.getByRole("button", { name: "Give full control" }).click();
      const all = w.getByRole("alertdialog");
      await all.scrollIntoViewIfNeeded();
      await w.screenshot({ path: `shots/remote-full-${colorScheme}.png` });
      assert(!(await calls(w)).some((c) => c.includes('"full"')), "not before the hours are chosen");
      await all.getByRole("button", { name: "6 hours" }).click();
      const said = await calls(w);
      for (const c of ['{"do":"later","project":"Bridges","on":true}', '{"do":"limits","on":true}', '{"do":"kept","at":1798060000}', '{"do":"full","hours":6}']) assert(said.includes(`remote ${c}`), c);
      await w.keyboard.press("Escape");
      await w.locator(".here[data-full]").getByText("Sam has full control, 6 h 0 min left").waitFor();
      await w.screenshot({ path: `shots/remote-full-here-${colorScheme}.png` });
      await w.close();

      // Trusted like the owner: a warning first, twelve hours in front, and it is seen at the bottom of the list.
      const u = await browser.newPage({ colorScheme, viewport: { width: 1400, height: 900 } });
      await u.goto(`${at}?shares`);
      await u.locator(".here-who").click();
      await u.getByRole("button", { name: "Trust Me Bro 😂: Turn on" }).click();
      const warn = u.getByRole("alertdialog", { name: "Trust Sam like yourself?" });
      await warn.scrollIntoViewIfNeeded();
      await u.screenshot({ path: `shots/remote-trust-${colorScheme}.png` });
      assert(!(await calls(u)).some((c) => c.includes('"trust"')), "not before the warning is answered");
      assert.deepEqual(await warn.getByRole("button").allInnerTexts(), ["Cancel", "For 12 hours", "Until I end it"]);
      await warn.getByRole("button", { name: "For 12 hours" }).click();
      assert((await calls(u)).includes('remote {"do":"trust","on":true,"hours":12}'));
      await u.getByRole("button", { name: "Trust Me Bro 😂: End it" }).scrollIntoViewIfNeeded();
      await u.screenshot({ path: `shots/remote-trust-on-${colorScheme}.png` });
      await u.keyboard.press("Escape");
      await u.locator(".here[data-full]").getByText("Sam is trusted like you, 12 h 0 min left").waitFor();
      await u.close();

      // The owner lets a project go to the guest's computer, after a look at what goes; then its chats have a button.
      const h = await browser.newPage({ colorScheme, viewport: { width: 1400, height: 900 } });
      h.on("pageerror", (x) => problems.push(String(x)));
      await h.goto(`${at}?shares&helps`);
      await h.locator('nav button.row[aria-label^="footbridge ("]').click();
      await h.getByText("Found it.").waitFor();
      assert.equal(await h.getByRole("button", { name: "Run on Sam's computer" }).count(), 0, "not before a yes for the project");
      await h.keyboard.press("Control+,");
      await h.getByRole("button", { name: "Remote", exact: true }).click();
      await h.getByText("Helps now, with 8 processors and 12 GB of memory.").waitFor();
      await h.getByRole("switch", { name: "Sam's computer may have footbridge" }).click();
      const look = h.getByRole("alertdialog", { name: "Copy footbridge to Sam's computer?" });
      await look.getByText("What stays here (1)").click();
      await look.getByText(".env").waitFor();
      assert(!(await calls(h)).some((c) => c.includes('"lend"')), "not before the list was shown");
      await look.scrollIntoViewIfNeeded();
      await h.screenshot({ path: `shots/remote-lend-${colorScheme}.png` });
      await look.getByRole("button", { name: "Allow" }).click();
      await look.waitFor({ state: "detached" });
      // A folder no session works in: looked for here, and its files are shown before the yes too. One that is too big says how it goes.
      assert.equal(await h.getByRole("switch", { name: "Sam's computer may have notes" }).count(), 0);
      await h.getByRole("button", { name: "Add a folder…" }).click();
      await h.getByRole("button", { name: "notes", exact: true }).click(); await h.getByRole("button", { name: /^Use notes|notes$/ }).last().click();
      const added = h.getByRole("alertdialog", { name: "Copy notes to Sam's computer?" });
      await added.getByText("too much to go as a whole").waitFor(); await h.waitForTimeout(300);
      assert.ok(await added.evaluate((e) => { const r = e.getBoundingClientRect(); return e.contains(document.elementFromPoint(r.left + 30, r.top + 24)) && e.contains(document.elementFromPoint(r.left + 30, r.bottom - 10)); }), "the whole question is in view");
      assert(!(await calls(h)).some((c) => c.includes('"lend"') && c.includes("/notes")), "not before the list was shown");
      await h.screenshot({ path: `shots/remote-add-${colorScheme}.png` });
      await added.getByRole("button", { name: "Allow" }).click();
      const now = h.getByRole("switch", { name: "Sam's computer may have notes" }); await now.waitFor(); assert.equal(await now.getAttribute("aria-checked"), "true");
      await h.keyboard.press("Escape");
      await h.getByRole("button", { name: "Run on Sam's computer" }).click();
      assert.match(await h.locator(".composer textarea").inputValue(), /^Run this on Sam's computer with `marigold-remote run -- COMMAND`/);
      await h.screenshot({ path: `shots/remote-run-${colorScheme}.png` });
      await h.close();

      // A guest changes the mode, not to a freer one than there is to choose, sees the limits, and saves a file.
      const m = await browser.newPage({ colorScheme, viewport: { width: 1400, height: 900 } });
      m.on("pageerror", (x) => problems.push(String(x)));
      await m.goto(`${at}?remote&limits`);
      await m.locator("nav button.row", { hasText: "footbridge" }).click();
      await m.getByText("41%").waitFor();
      await m.getByRole("button", { name: /^Mode: Manual|Manual/ }).first().click();
      assert.equal(await m.getByRole("menuitemradio").count(), 3, "no auto for a guest");
      await m.waitForTimeout(300);
      await m.screenshot({ path: `shots/guest-mode-${colorScheme}.png` });
      await m.getByRole("menuitemradio", { name: /^Plan/ }).click();
      await m.waitForFunction(() => window.calls.some((c) => c.includes('"mode":{"to":"plan"}')));
      await m.getByRole("button", { name: "Files" }).click();
      await m.getByRole("button", { name: "Save to your downloads" }).click();
      await m.getByText("Saved: C:").waitFor();
      await m.screenshot({ path: `shots/guest-saved-${colorScheme}.png` });
      await m.close();

      // The guest's side: from the invitation to the session.
      const g = await browser.newPage({ colorScheme, viewport: { width: 1400, height: 900 } });
      g.on("pageerror", (x) => problems.push(String(x)));
      const shot = (n) => g.screenshot({ path: `shots/guest-${n}-${colorScheme}.png` });
      await g.goto(at);
      await g.evaluate(() => (document.documentElement.style.zoom = "0.9"));
      await g.locator("nav button.row").first().waitFor();
      await g.keyboard.press("Control+,");
      await g.getByRole("button", { name: "Remote", exact: true }).click();
      await g.getByLabel("Invitation").fill("marigold-123");
      assert(await g.getByRole("button", { name: "Connect" }).isDisabled());
      const invite = `marigold-${"3f9a07c1".repeat(8)}`;
      await g.getByLabel("Invitation").fill(invite);
      await g.getByRole("button", { name: "Connect" }).click();
      await g.getByRole("heading", { name: "Shared with you" }).waitFor();
      assert((await calls(g)).includes(`join ${invite}`));
      await g.locator('nav button.row', { hasText: "footbridge" }).click();
      await g.getByText("Found it.").waitFor();
      await g.getByText("From the owner").waitFor();
      await shot("work");
      // Only what a guest may do is there.
      for (const name of ["Terminal", "Settings", "Overview"]) assert.equal(await g.getByRole("button", { name: new RegExp(`^${name}`) }).count(), 0, `no ${name} for a guest`);
      // A plan in the browser, a new session of their own, and the same one again after a yes.
      await g.getByText("A plan waits for an answer").waitFor();
      await g.getByRole("button", { name: "Open", exact: true }).first().click();
      await g.getByText("Opened in your browser.").waitFor();
      assert((await calls(g)).includes("page footbridge 38091"));
      await g.getByRole("button", { name: "Start again" }).click();
      await g.getByText("What runs in it stops.").waitFor();
      await shot("pages");
      assert(!(await calls(g)).some((c) => c.includes('"restart"')), "not before a yes");
      await g.getByRole("alertdialog").getByRole("button", { name: "Start again" }).click();
      await g.waitForFunction(() => window.calls.some((c) => c.includes('"restart":{}')));
      await g.getByRole("button", { name: "New session" }).click();
      await g.getByLabel("What is it for?").fill("arch");
      await shot("start");
      assert.equal(await g.getByText("2 subagents").count(), 1, "what runs is said once");
      await g.getByRole("button", { name: "Start", exact: true }).click();
      await g.waitForFunction(() => window.calls.some((c) => c.includes('"project":"Bridges","name":"arch"')));
      await g.getByLabel("What is it for?").waitFor({ state: "detached" });
      const box = g.locator(".composer textarea");
      await box.fill("Try the longer span");
      await box.press("Enter");
      await g.waitForFunction(() => window.calls.some((c) => c.includes('"say":{"text":"Try the longer span","pics":[]}')));
      await g.locator(".queue li", { hasText: "Try the longer span" }).waitFor();
      await g.locator("nav button.row", { hasText: "research" }).click();
      await g.getByText("You can read this session.").waitFor();
      assert.equal(await box.count(), 0, "nothing to write in where they may only read");
      await shot("reads");
      await g.getByRole("button", { name: "Files: not allowed yet" }).click();
      await g.getByText("Ask for them?").waitFor();
      await g.getByRole("button", { name: "Cancel" }).click();
      await g.getByRole("button", { name: "Ask to write" }).click();
      await g.getByRole("button", { name: "Ask", exact: true }).click();
      await g.getByText("Asked. It opens here").waitFor();
      await shot("asked");
      assert((await calls(g)).some((c) => c.includes('"wish":{') && c.includes('"name":"research","what":"write"')));
      await g.locator("nav button.row", { hasText: "shopfront" }).click();
      await g.getByText("shopfront asks something only the owner can answer.").waitFor();
      assert.equal(await g.getByPlaceholder("The owner has to answer first").count(), 1, "not told to answer what they can't");
      await shot("asks");
      // The line breaks and comes back: it says so, and takes the chat again.
      await g.evaluate(() => window.line({ line: "off", refused: false }));
      await g.getByText("The line broke.").waitFor();
      await shot("broke");
      const before = (await calls(g)).filter((c) => c.includes('"open"')).length;
      await g.evaluate(() => window.line({ line: "on" }));
      await g.getByText("The line broke.").waitFor({ state: "detached" });
      assert.equal((await calls(g)).filter((c) => c.includes('"open"')).length, before + 1);
      await g.getByText("Found it.").waitFor();
      await g.getByRole("button", { name: "My own sessions" }).click();
      await g.locator('nav button.row[aria-label^="footbridge ("]').waitFor();
      for (const [q, text] of [["wait", "Read these to the owner"], ["closed", "The owner isn't sharing right now"], ["refused", "The owner didn't let you in"], ["empty", "Nothing is shared with you yet"]]) {
        await g.goto(`${at}?remote&${q}`);
        await g.evaluate(() => (document.documentElement.style.zoom = "0.9"));
        await g.getByRole("heading", { name: text }).waitFor();
        await shot(q);
      }
      // Their computer helps: off until its space was tested, then a yes for each project, and one press ends what runs.
      await g.goto(`${at}?remote`);
      await g.getByRole("button", { name: "Help with heavy work" }).click();
      assert(await g.getByRole("radio", { name: "8 hours" }).isDisabled(), "not before the test");
      await g.getByRole("button", { name: "Test it" }).click();
      await g.getByText("It held: 3 ways out tried").waitFor();
      await shot("lend-tested");
      await g.getByRole("radio", { name: "8 hours" }).click();
      await g.getByRole("button", { name: "This computer helps" }).waitFor();
      await g.getByRole("button", { name: "Run without a space of its own…" }).click();
      assert(!(await calls(g)).some((c) => c.includes('"apart"')), "not before a second yes");
      await g.getByRole("alertdialog").getByRole("button", { name: "Cancel" }).click();
      await g.goto(`${at}?remote&lends`);
      await g.getByRole("button", { name: "Asks for this computer" }).click();
      await shot("lend");
      await g.evaluate(() => (document.documentElement.style.zoom = "0.9"));
      await g.getByRole("button", { name: "Allow", exact: true }).click();
      await g.getByRole("button", { name: "Stop", exact: true }).click();
      await g.getByText("they stopped it").waitFor();
      await g.getByLabel("Memory, GB").fill("12");
      await g.getByLabel("Memory, GB").press("Enter");
      await g.waitForFunction(() => window.calls.some((c) => c.includes('"memory_gb":12')));
      await g.getByText("Not while something is full screen").scrollIntoViewIfNeeded();
      await shot("lend-limits");
      for (const c of ['lend {"project":{"name":"shopfront","on":true}}', 'lend {"stop":{}}']) assert((await calls(g)).includes(c), c);
      await g.setViewportSize({ width: 800, height: 700 });
      assert(await g.evaluate(() => document.documentElement.scrollWidth <= innerWidth), "nothing sticks out in a small window");
      await shot("lend-small");
      await g.setViewportSize({ width: 1400, height: 900 });
      // Somebody without WSL can still be a guest, and is told so where the setting up is.
      await g.goto(`${at}?setup=no-wsl`);
      await g.getByRole("button", { name: "Somebody shares with you?" }).click();
      await g.getByRole("button", { name: "Open their sessions" }).waitFor();
      assert.equal(await g.getByRole("switch", { name: "Share my sessions" }).count(), 0);
      await shot("no-wsl");
      await g.goto(`${at}?remote&approve`);
      await g.locator("nav button.row", { hasText: "shopfront" }).click();
      await g.locator(".ask .choices button").first().click();
      await g.waitForFunction(() => window.calls.some((c) => c.includes('"answer":{"text"')));
      await g.close();
    }],
    ["edge", async () => {
      // The edges between the parts can be dragged, and a session's own line is read whole.
      const e = await browser.newPage({ colorScheme, viewport: { width: 1400, height: 820 } });
      e.on("pageerror", (x) => problems.push(String(x)));
      await e.goto(at);
      await e.locator('nav button.row[aria-label^="footbridge ("]').click();
      await e.getByText("Found it.").waitFor();
      const wide = (q) => e.locator(q).evaluate((x) => Math.round(x.getBoundingClientRect().width));
      const edge = e.getByRole("separator", { name: "Width of the session list" });
      const drag = async (what, by) => { const b = await what.boundingBox(), x = b.x + b.width / 2, y = b.y + 80; await e.mouse.move(x, y); await e.mouse.down(); await e.mouse.move(x + by / 2, y, { steps: 3 }); await e.mouse.move(x + by, y, { steps: 3 }); await e.mouse.up(); };
      assert.equal(await wide("nav"), 300);
      const chat = await wide("main");
      await drag(edge, 120);
      assert.equal(await wide("nav"), 420);
      assert.equal(await wide("main"), chat - 120);
      await e.reload();
      await edge.waitFor();
      assert.equal(await wide("nav"), 420, "it stays, also after a restart");
      await drag(edge, 500);
      assert.equal(await wide("nav"), 520, "the chat keeps room");
      await drag(edge, -900);
      assert.equal(await wide("nav"), 220);
      // At another text size the edge stays under the pointer too.
      await e.evaluate(() => (document.documentElement.style.zoom = 0.9));
      const thin = await wide("nav");
      await drag(edge, 90);
      assert.ok(Math.abs((await wide("nav")) - thin - 90) <= 1, `at 90% the edge goes as far as the pointer: ${(await wide("nav")) - thin}`);
      await drag(edge, -900);
      await e.evaluate(() => (document.documentElement.style.zoom = ""));
      await edge.focus();
      await e.keyboard.press("ArrowRight");
      assert.equal(await wide("nav"), 236);
      // A line that is longer than the list goes on below, and is cut only after two.
      await e.evaluate(() => window.say.sessions({ rows: window.say.rows.map((r) => (r.name === "notes" ? { ...r, doing: "Comparing the third chapter with the lecture and all of its figures, tables and sources again" } : r.name === "research" ? { ...r, doing: "Short line" } : r)) }));
      const lines = (n) => e.locator(`nav button.row[aria-label^="${n} ("] .line`).evaluate((x) => Math.round(x.getBoundingClientRect().height / 20));
      await e.waitForFunction(() => [...document.querySelectorAll("nav .line")].some((x) => x.textContent.startsWith("Comparing")));
      assert.equal(await lines("notes"), 2);
      assert.equal(await lines("research"), 1);
      await e.screenshot({ path: `shots/edge-${colorScheme}.png` });
      await edge.dblclick();
      assert.equal(await wide("nav"), 300, "a double click puts it back");
      // Folded there is nothing to drag; the edge on the other side is dragged the same way.
      await e.keyboard.press("Control+b");
      assert.equal(await edge.count(), 0);
      await e.keyboard.press("Control+b");
      await e.locator('nav button.row[aria-label^="footbridge ("]').click();
      await e.getByRole("button", { name: /^Files/ }).first().click();
      const right = e.getByRole("separator", { name: "Size of the side panel" });
      await right.waitFor();
      await e.waitForTimeout(500);
      const was = await wide("#side");
      await drag(right, -90);
      assert.ok(Math.abs((await wide("#side")) - was - 90) < 4, "the right edge too");
      // A small window gives the chat more than half, whatever was chosen.
      await e.keyboard.press("Escape");
      await e.evaluate(() => localStorage.setItem("list-width", "520"));
      await e.setViewportSize({ width: 800, height: 700 });
      await e.reload();
      await edge.waitFor();
      assert.equal(await wide("nav"), 360);
      await e.close();
    }],
    ["caret", async () => {
      // The drawn caret (caret.ts) stands where the box's own would, in the colour of the flower.
      const c = await browser.newPage({ colorScheme, deviceScaleFactor: 1.5, viewport: { width: 1180, height: 780 } });
      c.on("pageerror", (e) => problems.push(String(e)));
      await c.goto(at);
      await c.locator('nav button.row[aria-label^="footbridge ("]').click();
      await c.getByText("Found it.").waitFor();
      const box = c.locator(".composer textarea");
      // By then the box has its new height, and the caret has arrived.
      const look = () => c.waitForTimeout(400).then(() => c.evaluate(() => {
        const l = document.querySelector(".caret"), b = document.activeElement;
        const r = l?.getBoundingClientRect(), f = b.getBoundingClientRect();
        return { there: !!l, x: r && r.x - f.x, y: r && r.y - f.y, h: r?.height, wide: f.width, tall: f.height, own: getComputedStyle(b).caretColor };
      }));
      const near = (a, b, what) => assert.ok(Math.abs(a - b) <= 1, `${what}: ${a}, not ${b}`);
      await box.fill("");
      const first = await look();
      near(first.x, 14, "an empty box: at its start");
      assert.equal(first.own, "rgba(0, 0, 0, 0)", "one caret, not two");
      await c.keyboard.type("one");
      // Fast typing: the letters are there at once, and the caret stays with them. Moved, it glides.
      const behind = () => c.evaluate(() => { const l = document.querySelector(".caret"), m = (t) => new DOMMatrix(t).m41; window.behind = []; const f = () => (window.behind.push(Math.abs(m(l.style.transform) - m(getComputedStyle(l).transform))), (window.beat = requestAnimationFrame(f))); f(); });
      const most = () => c.evaluate(() => (cancelAnimationFrame(window.beat), Math.max(...window.behind)));
      await behind();
      await c.keyboard.type("wmwmwmwmwmwm", { delay: 30 });
      const trail = await most();
      assert.ok(trail <= 3.1, `it trails ${trail}px behind what you type`);
      await look(); // the last letter stands
      // The same at every text size: at 90% it once stood a tenth of the line behind the letters.
      const at100 = (await box.fill(""), await c.keyboard.type("d".repeat(28)), await look());
      for (const size of [0.9, 1.1, 1.25]) {
        await c.evaluate((z) => (document.documentElement.style.zoom = z), size);
        await c.keyboard.type("d");
        await c.keyboard.press("Backspace");
        const l = await look();
        // Against the same words laid out on the page: letters are not exactly 10% narrower at 90%.
        const wide = await box.evaluate((b) => { const s = document.createElement("span"); s.style.cssText = "position:absolute;visibility:hidden;white-space:pre"; s.style.font = getComputedStyle(b).font; s.textContent = b.value; b.parentElement.append(s); const w = s.getBoundingClientRect().width; s.remove(); return w; });
        near(l.x, 14 * size + wide, `text at ${size * 100}%: after the last letter`);
        assert.ok(Math.abs(l.y - at100.y * size) <= 2, `text at ${size * 100}%: on the line`);
        assert.ok(Math.abs(l.h - at100.h * size) <= 2, `text at ${size * 100}%: as tall as the line`);
        await c.locator(".composer").screenshot({ path: `shots/caret-${colorScheme}-${Math.round(size * 100)}.png` });
      }
      await c.evaluate(() => (document.documentElement.style.zoom = ""));
      await box.fill("onewmwmwmwmwmwm");
      await look();
      // Read from the movement itself: 90 ms can pass between two pictures on a busy machine.
      await c.evaluate(() => { const go = Element.prototype.animate; Element.prototype.animate = function (k, o) { if (this.matches(".caret")) window.glide = k.transform.map((t) => new DOMMatrix(t).m41); return go.call(this, k, o); }; });
      await c.keyboard.press("Home");
      await c.waitForFunction(() => window.glide);
      const [from, to] = await c.evaluate(() => window.glide);
      assert.ok(from - to > 100, `moved, it glides all the way: ${from} to ${to}`);
      await box.fill("one");
      const typed = await look();
      assert.ok(typed.x > first.x + 10, "it goes with what you type");
      for (const n of [1, 2]) {
        await c.keyboard.press("Shift+Enter");
        const l = await look();
        near(l.x, 14, "a new line starts at the start");
        near(l.y, typed.y + 24 * n, "a new line is one line down");
      }
      await c.keyboard.type("x");
      await c.keyboard.press("ArrowUp");
      near((await look()).y, typed.y + 24, "an empty line between two others");
      // Letters of one width: arithmetic.
      await box.fill("/mo");
      const at3 = (await look()).x;
      await c.keyboard.type("del");
      near((await look()).x - 14, (at3 - 14) * 2, "six letters are twice three");
      await box.fill("word ".repeat(60));
      const wrapped = await look();
      assert.ok(wrapped.y > typed.y + 24 && wrapped.x < wrapped.wide, "it wraps with the text");
      await box.fill("line\n".repeat(30) + "end");
      const low = await look();
      assert.ok(low.there && low.y > 0 && low.y + low.h <= low.tall, "a long draft: at its end, in the box");
      await box.evaluate((e) => (e.scrollTop = 0));
      await c.waitForFunction(() => !document.querySelector(".caret"), null, { timeout: 2000 }); // scrolled away
      await box.fill("مرحبا");
      const arabic = await look();
      assert.ok(arabic.x > arabic.wide / 2 && arabic.x < arabic.wide - 30, "Arabic: left of the word, on the right");
      // Marked text has no caret; and it is the box's own again without the focus.
      await c.keyboard.press("Control+a");
      assert.equal((await look()).there, false);
      await c.keyboard.press("ArrowLeft");
      assert.equal((await look()).there, true);
      await box.evaluate((e) => e.blur());
      assert.equal(await c.locator(".caret, [data-caret]").count(), 0);
      // What is sent leaves the box, and the caret goes back with it.
      await box.fill("send this");
      await c.keyboard.press("Enter");
      await c.waitForFunction(() => document.querySelector(".composer textarea").value === "");
      near((await look()).x, 14, "after sending: at the start");
      // Any other box: Ctrl+K. To be seen on both grounds.
      await box.fill("The caret glides");
      await look();
      const seen = await c.evaluate(() => {
        const lum = (v) => { const p = document.createElement("canvas").getContext("2d"); p.fillStyle = v; p.fillRect(0, 0, 1, 1); const [r, g, b] = [...p.getImageData(0, 0, 1, 1).data].map((x) => ((x /= 255) <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
        const of = (n) => lum(getComputedStyle(document.documentElement).getPropertyValue(n).trim()), on = (a, b) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
        return [on(of("--caret"), of("--lift")), on(of("--caret"), of("--panel"))];
      });
      assert.ok(seen.every((r) => r >= 3), `the caret is seen on what it stands on: ${seen}`);
      await c.evaluate(() => document.querySelector(".caret").getAnimations().forEach((a) => (a.pause(), (a.currentTime = 0))));
      await c.locator(".dock").first().screenshot({ path: `shots/caret-${colorScheme}.png` });
      await c.keyboard.press("Control+k");
      await c.getByPlaceholder("Search sessions, files and actions").waitFor();
      await c.waitForTimeout(400);
      const k0 = await look();
      await c.keyboard.type("foot");
      const k = await look();
      assert.ok(k.there && k.x > k0.x + 10 && k.y >= 0 && k.y + k.h <= k.tall, "the caret in Ctrl+K");
      const off = await caretOff(c);
      assert.ok(Math.abs(off) <= 1.5, `and it stands after the last letter: ${off}`);
      await c.keyboard.press("Escape");
      // Windows' animations are off: the box's own, in the same colour.
      await c.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await box.fill("still");
      const calm = await look();
      assert.equal(calm.there, false);
      assert.notEqual(calm.own, "rgba(0, 0, 0, 0)", "never without a caret");
      await c.close();
    }],
    ["ux", async () => {
      // What people looked for and didn't find (walk.plan.mjs has the ways themselves).
      const u = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      u.on("pageerror", (e) => problems.push(String(e)));
      const row = (n) => u.locator(`nav button.row[aria-label^="${n} ("]`), box = u.locator(".composer textarea"), calls = (s) => u.evaluate((s) => window.calls.filter((c) => c.startsWith(s)), s);
      const say = (rows) => u.evaluate((rows) => window.say.sessions({ rows: window.say.rows.map((r) => ({ ...r, ...rows[r.name] })) }), rows);
      await u.goto(at);
      // The row that waits says what for, and the question names the session.
      assert.match(await row("shopfront").innerText(), /git push origin fix-support/);
      await u.getByRole("heading", { name: "shopfront wants to run this" }).waitFor();
      // Come here with the box empty: its numbers answer, and Enter does nothing.
      await row("footbridge").click();
      await u.getByText("Found it.").waitFor();
      await u.keyboard.press("Control+1");
      await u.waitForFunction(() => document.activeElement?.tagName === "H2");
      await u.waitForTimeout(450);
      await u.keyboard.press("Enter");
      assert.deepEqual(await calls("answer"), [], "Enter approves nothing");
      await u.keyboard.press("1");
      await u.waitForFunction(() => window.calls.includes("answer shopfront 0"));
      // What finishes while you are elsewhere is new until you look, also after a restart. One you stopped isn't.
      const fresh = () => u.locator("nav .row[data-new] .name").allInnerTexts();
      assert.deepEqual(await fresh(), []);
      await row("footbridge").click();
      await say({ notes: { status: "working", since_ms: Date.now() } });
      await say({ notes: { status: "idle", note: "Written down.", since_ms: Date.now() + 5 }, research: { note: "", since_ms: Date.now() + 5 } });
      await u.waitForFunction(() => document.querySelectorAll("nav .row[data-new]").length === 1);
      assert.deepEqual(await fresh(), ["notes"]);
      assert.match(await row("notes").getAttribute("aria-label"), /finished, and you haven't looked yet/);
      await row("notes").click();
      await u.waitForFunction(() => !document.querySelector("nav .row[data-new]"));
      // The third click on a session shows its key, for a moment; who uses the key isn't told again.
      await u.evaluate(() => localStorage.removeItem("key-hints"));
      await u.reload();
      for (const n of ["research", "old-run"]) await row(n).click();
      assert.equal(await u.locator("nav .row kbd").count(), 0);
      await row("footbridge").click();
      assert.equal(await row("footbridge").locator("kbd").innerText(), "Ctrl+2");
      await u.keyboard.press("Control+3");
      assert.equal(await u.locator("nav .row kbd").count(), 0);
      for (const n of ["notes", "research", "footbridge", "research"]) await row(n).click();
      assert.equal(await u.locator("nav .row kbd").count(), 0, "known by now");
      // Everything can be found by another word for it.
      await row("footbridge").click();
      await u.getByText("Found it.").waitFor();
      for (const [word, name] of [["kill", "Stop the session…"], ["cancel", "Stop what it's doing"], ["title", "Rename"], ["favorite", "Pin"], ["diff", "Files"], ["dark", "Settings"], ["last week", "Resume"], ["voice", "Talk instead of typing"], ["original", "Open in a terminal window"]]) {
        await u.keyboard.press("Control+k");
        await u.getByPlaceholder("Search sessions, files and actions").fill(word);
        const hit = u.locator(".find [cmdk-item]").first();
        await hit.waitFor();
        assert.ok((await hit.innerText()).startsWith(name), `"${word}" finds ${name}, not ${await hit.innerText()}`);
        await u.keyboard.press("Escape");
      }
      await u.keyboard.press("Control+k");
      await u.keyboard.type("cancel");
      await u.keyboard.press("Enter");
      await u.waitForFunction(() => window.calls.includes("interrupt footbridge"));
      // Files that were changed are found by name too, and open beside the chat.
      await row("footbridge").click();
      await u.keyboard.press("Control+k");
      assert.equal(await u.getByRole("option", { name: /solver\.rs/ }).count(), 0, "not in the way before you type");
      await u.keyboard.type("solver");
      await u.getByRole("option", { name: /solver\.rs/ }).waitFor();
      await u.screenshot({ path: `shots/find-file-${colorScheme}.png` });
      await u.keyboard.press("Enter");
      await u.waitForFunction(() => window.calls.includes("show /home/me/Projects/footbridge/src/solver.rs"));
      // The real thing, in a terminal window: from the top of the chat, and found by other words.
      await u.getByRole("button", { name: "Open in a terminal window" }).click();
      await u.waitForFunction(() => window.calls.includes("terminal footbridge"));
      await u.screenshot({ path: `shots/head-${colorScheme}.png` });
      // And what the other sessions made, by its title, also when one file became two pages.
      await row("footbridge").click();
      await u.keyboard.press("Control+k");
      await u.keyboard.type("tide");
      await u.getByText("Looking in the other sessions…").waitFor();
      await u.getByRole("option", { name: /Tide tables.*notes/ }).waitFor();
      await u.locator(".find-note").waitFor({ state: "detached" });
      assert.equal(await u.locator(".find [cmdk-item]").count(), 3);
      await u.screenshot({ path: `shots/find-there-${colorScheme}.png` });
      await u.getByRole("option", { name: /Tide prices/ }).click();
      await u.waitForFunction(() => window.calls.includes("show /tmp/publish/index.html"));
      await u.getByRole("heading", { name: "footbridge" }).waitFor();
      // The model stands under the name, and opens Claude's own menu; what you are writing stays.
      await row("notes").click();
      await box.fill("half a thought");
      await u.getByRole("button", { name: "Opus 5.5. Change the model" }).click();
      await u.waitForFunction(() => window.calls.some((c) => c === "send notes /model"));
      assert.equal(await box.inputValue(), "half a thought");
      // The mode stands beside where you write: from its list, or the next one with Shift+Tab, and you go on writing.
      const mode = (n) => u.getByRole("button", { name: `Mode: ${n}`, exact: true });
      await u.getByText("Your pick is the default for new sessions").first().waitFor(); // the model's menu stands where you write
      await u.evaluate(() => window.say.menu({ session: "notes", menu: null }));
      await mode("Auto").click();
      await u.getByRole("menuitemradio", { name: /^Auto/, checked: true }).waitFor();
      await u.screenshot({ path: `shots/mode-${colorScheme}.png` });
      await u.getByRole("menuitemradio", { name: /^Plan/ }).click();
      await mode("Plan").waitFor();
      await u.waitForFunction(() => document.activeElement?.matches(".composer textarea"));
      for (const n of ["Auto", "Manual"]) await u.keyboard.press("Shift+Tab"), await mode(n).waitFor();
      assert.deepEqual([await calls("mode"), await box.inputValue()], [["mode notes plan", "mode notes next", "mode notes next"], "half a thought"]);
      // One that was started without plan mode: it says so, and nothing restarts before you say yes.
      await row("footbridge").click();
      await mode("Auto").click();
      await u.getByRole("menuitemradio", { name: /^Plan/ }).click();
      await u.getByRole("heading", { name: "Restart footbridge in plan mode?" }).waitFor();
      assert.deepEqual(await calls("restart"), []);
      await u.screenshot({ path: `shots/mode-restart-${colorScheme}.png` });
      await u.getByRole("button", { name: "Restart in plan mode" }).click();
      await u.waitForFunction(() => window.calls.includes("restart footbridge in plan mode"));
      // Over a question Shift+Tab would answer it: nothing is pressed.
      await row("shopfront").click();
      await u.getByRole("heading", { name: "shopfront wants to run this" }).waitFor();
      assert.ok(await u.locator(".composer .mode").count() === 0 || await u.locator(".composer .mode").isDisabled());
      const before = (await calls("mode")).length;
      await box.focus().catch(() => {});
      await u.keyboard.press("Shift+Tab");
      assert.equal((await calls("mode")).length, before);
      // A subagent's own box has the keys as soon as it is there.
      await row("footbridge").click();
      await u.locator("nav .subs").getByRole("button", { name: /Check the plot code/ }).click();
      await u.waitForFunction(() => document.activeElement?.matches("[role=dialog] textarea"));
      await u.keyboard.press("Escape");
      // The advisor: asked, whom, how long; what is sealed is said to be. One without an answer isn't shown once something follows.
      const advice = (items) => u.evaluate((items) => window.say.chat({ session: "footbridge", update: { from: 4, earlier: false, items } }), items);
      const asked = { kind: "advice", model: "claude-fable-5-2", since_ms: Date.now() - 134_000, until_ms: null, failed: false, text: null };
      await advice([asked]);
      await u.getByRole("button", { name: /^Asking the advisor, Fable 5\.2/ }).getByText("2m").waitFor();
      await advice([asked, { ...asked, until_ms: Date.now() - 60_000 }]);
      const sealed = u.getByRole("button", { name: /^Asked the advisor, Fable 5\.2\s*1m$/ });
      await sealed.click();
      await u.getByText("nobody but Claude can read them").waitFor();
      assert.equal(await u.getByRole("button", { name: /^Asking the advisor/ }).count(), 0);
      await advice([{ ...asked, until_ms: Date.now(), text: { text: "Look at the **load cases**.", cut: false } }, { ...asked, until_ms: Date.now(), failed: true }]);
      await u.getByRole("button", { name: /^Asked the advisor.*failed$/ }).waitFor();
      await u.getByRole("button", { name: /^Asked the advisor/ }).first().click();
      await u.locator("[role=log] strong", { hasText: "load cases" }).waitFor();
      // "Latest" goes away when it is pressed: the keys go to the message box, not to nowhere.
      await row("notes").click();
      await row("footbridge").click();
      await advice(Array.from({ length: 40 }, (_, i) => ({ kind: "reply", text: `Line ${i}`, cut: false })));
      await u.getByText("Line 39").waitFor();
      await u.locator("[role=log]").hover();
      await u.mouse.wheel(0, -600);
      await u.getByRole("button", { name: "Latest" }).focus();
      await u.keyboard.press("Enter");
      await u.locator(".latest").waitFor({ state: "detached" });
      assert.ok(await u.evaluate(() => document.activeElement.matches(".composer textarea")), "the keys are in the message box");
      // Up in small steps, as a touchpad does, while the answer goes on: nothing pulls the reader back. Down at the end it follows again.
      const talk = u.locator("[role=log]"), left = () => talk.evaluate((e) => e.scrollHeight - e.scrollTop - e.clientHeight);
      let line = 41;
      const goesOn = () => u.evaluate((i) => window.say.chat({ session: "footbridge", update: { from: i, items: [{ kind: "reply", text: `More ${i}`, cut: false }], earlier: false } }), line++);
      await talk.hover();
      await u.waitForTimeout(400);
      let text = "";
      for (let i = 0; i < 20; i++) {
        await u.mouse.wheel(0, -4);
        text += `word${i} and a few more words so that it goes on to another line. `.repeat(2);
        await u.evaluate((text) => window.say.chat({ session: "footbridge", update: { from: 40, items: [{ kind: "reply", text, cut: false }], earlier: false } }), text);
        await u.waitForTimeout(25);
      }
      const up = await left();
      assert.ok(up > 120, `scrolled up gently while it writes: ${up}px from the end`);
      await goesOn(); await u.waitForTimeout(300);
      assert.ok((await left()) >= up, "and it stays there");
      await u.mouse.wheel(0, 5000); await u.waitForTimeout(200);
      await goesOn(); await u.waitForTimeout(500);
      assert.ok((await left()) < 5, "back at the end it follows again");
      // With the keys too: one line up is up.
      await talk.focus(); await u.keyboard.press("ArrowUp"); await goesOn(); await u.waitForTimeout(400);
      assert.ok((await left()) > 30, "one press up leaves the end");
      await u.keyboard.press("End"); await u.waitForTimeout(400); await goesOn(); await u.waitForTimeout(500);
      assert.ok((await left()) < 5, "End follows again");
      // The session's tile in the corner: as far from the side as from the top.
      const corner = await u.evaluate(() => { const p = document.querySelector(".pane > .head").parentElement.getBoundingClientRect(), f = document.querySelector(".head .face").getBoundingClientRect(); return [f.left - p.left, f.top - p.top]; });
      assert.ok(Math.abs(corner[0] - corner[1]) < 1, `the corner is even: ${corner}`);
      // An opened command: its two parts, no box that scrolls, all of it when asked, and a sign stays the letters it was written with.
      await u.evaluate(() => window.say.chat({ session: "footbridge", update: { from: 0, earlier: false, items: [{ kind: "tool", id: "x", name: "Bash", summary: "Running ls -la", detail: { text: "cd app; ls -la <b>", cut: false }, files: [], made: null, result: { text: { text: "a !== b\n".repeat(40), cut: false }, error: false, images: 0 } }] } }));
      const ran = u.getByRole("button", { name: "Ran ls -la" });
      await ran.click();
      assert.deepEqual(await u.locator(".part pre").evaluateAll((all) => all.map((e) => [e.textContent.split("\n").length, getComputedStyle(e).overflowY, getComputedStyle(e).fontVariantLigatures])), [[1, "hidden", "none"], [40, "hidden", "none"]]);
      const folded = (await u.locator(".part pre").last().boundingBox()).height;
      await u.getByRole("button", { name: "Show all 40 lines" }).click();
      await u.waitForTimeout(500);
      assert.ok((await u.locator(".part pre").last().boundingBox()).height > folded + 100, "all of it");
      await u.getByRole("button", { name: "Show less" }).click();
      await u.waitForTimeout(500);
      assert.equal(Math.round((await u.locator(".part pre").last().boundingBox()).height), Math.round(folded));
      // Sending, with the pauses of a real session: the message goes up once. It is never gone, never twice, never in the queue, and the
      // box is empty in the same picture in which the message is in the chat.
      await u.goto(`${at}?real`);
      await row("notes").click();
      await u.getByText("Found it.").waitFor();
      await box.fill("Okay, so here is a test of the dictation in the text box, just to see if it works. ".repeat(3).trim());
      await u.waitForTimeout(450);
      await u.evaluate(() => {
        window.seen_ = [];
        const look = () => {
          const all = [...document.querySelectorAll("[role=log] .you")], mine = all.filter((e) => e.textContent.startsWith("Okay, so"));
          window.seen_.push({ t: performance.now(), over: document.querySelector("[role=log]").textContent.includes("It works."), n: mine.length, y: mine[0]?.getBoundingClientRect().y ?? null, box: document.querySelector(".composer textarea").value.length, pale: mine[0] ? Number(getComputedStyle(mine[0]).opacity) < 0.99 : false, queue: !!document.querySelector(".dock ol, .dock .queue") });
          if (window.seen_.length < 90) requestAnimationFrame(look);
        };
        requestAnimationFrame(look);
      });
      await u.keyboard.press("Enter");
      await u.waitForFunction(() => window.seen_.length >= 90);
      const seen = await u.evaluate(() => window.seen_), first = seen.findIndex((s) => s.n > 0), sent = seen.slice(first).filter((s) => !s.over);
      assert.ok(first >= 0 && sent.every((s) => s.n === 1), `there once, all the time: ${seen.map((s) => s.n).join("")}`);
      assert.ok(sent.every((s) => s.box === 0 && !s.pale), "not in the box as well, and not pale");
      const ys = sent.map((s) => s.y), downs = ys.filter((y, i) => i && y > ys[i - 1] + 1);
      assert.deepEqual(downs, [], "it only goes up");
      const steps = ys.map((y, i) => (i ? ys[i - 1] - y : 0));
      // A big step is only allowed where the browser itself skipped frames (a busy computer).
      const big = steps.findIndex((d) => d >= (ys[0] - ys.at(-1)) * 0.6), late = big > 0 ? sent[big].t - sent[big - 1].t : 0;
      assert.ok(big < 0 ? steps.filter((d) => Math.round(d) > 0).length >= 4 : late > 34, `in steps, not in one jump: ${steps.map(Math.round).filter(Boolean)}, the big one after ${Math.round(late)} ms`);
      await u.goto(at);
      await row("footbridge").click();
      await u.getByText("Found it.").waitFor();
      // Two in one folder: it says so, and doesn't offer the conversation the other one is in.
      await u.keyboard.press("Control+Shift+n");
      const start = u.getByRole("dialog", { name: "New session" });
      await start.getByRole("option", { name: /^footbridge/ }).click();
      await start.getByText("footbridge is open here too: changes can clash.").waitFor();
      assert.equal(await start.getByRole("checkbox").count(), 0);
      await start.getByLabel("Folder", { exact: true }).fill("/tmp");
      await start.getByRole("checkbox").waitFor();
      await u.close();
    }],
    ["work", async () => {
      // How much runs: a line above the message box, once, and a list of it. Everything in it opens.
      const w = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      w.on("pageerror", (e) => problems.push(String(e)));
      w.on("console", (m) => m.type() === "error" && problems.push(m.text()));
      const did = (start) => w.evaluate((s) => window.calls.filter((c) => c.startsWith(s)), start);
      await w.goto(`${at}?busy`);
      await w.locator('nav button.row[aria-label^="footbridge ("]').click();
      const line = w.locator(".running-line");
      await line.waitFor();
      assert.equal(await line.count(), 1, "one line of what runs");
      assert.equal(await line.innerText(), "2 subagents\n1 workflow, 33 of 48 agents done\n3 background commands");
      await w.locator("nav .subs").getByText("+ 1 subagent, 3 commands").waitFor();
      await line.click();
      await w.locator(".running-list").getByRole("button", { name: /^check-every-sheet/ }).click();
      const flow = w.getByRole("dialog", { name: "check-every-sheet" });
      await flow.getByText("33 of 48").waitFor();
      await flow.getByText("24 of 24 done").waitFor();
      // One of its agents: read only, and it says why. Back to the workflow.
      await flow.getByRole("button", { name: /^Sheet 10, both answers/ }).click();
      await w.getByText("no way to write to a workflow's agents").waitFor();
      await w.getByRole("button", { name: /^Back/ }).click();
      await flow.getByText("33 of 48").waitFor();
      await w.keyboard.press("Escape");
      await flow.waitFor({ state: "detached" });
      // A command: what it prints; stopping it stops only it.
      await w.locator(".running-list").getByRole("button", { name: /^Start the site/ }).click();
      const job = w.getByRole("dialog", { name: "Start the site for a look" });
      await job.getByText("GET /sheet/60").waitFor();
      await job.getByRole("button", { name: "Stop command", exact: true }).click();
      await job.getByText(/ago/).first().waitFor();
      assert.deepEqual(await did("end"), ["end footbridge job b-dev"]);
      await w.keyboard.press("Escape");
      await line.getByText("2 background commands").waitFor();
      // A subagent takes a message, and says so when it doesn't get there.
      await w.locator(".running-list").getByRole("button", { name: /^Check the plot code/ }).click();
      const agent = w.getByRole("dialog", { name: "Check the plot code" }), tell = agent.getByRole("textbox");
      await tell.fill("Look at the load cases too");
      await tell.press("Enter");
      await agent.getByRole("region", { name: "It reads this next" }).getByText("Look at the load cases too").waitFor();
      assert.deepEqual(await did("tell"), ["tell footbridge a-plot Look at the load cases too"]);
      assert.equal(await tell.inputValue(), "");
      await tell.fill("this will fail");
      await tell.press("Enter");
      await agent.getByRole("alert").getByText("it isn't running any more").waitFor();
      assert.equal(await tell.inputValue(), "this will fail", "what you wrote stays");
      // Talking works there too, into that box and not into the other.
      await tell.fill("");
      await w.keyboard.down(" "); await w.waitForTimeout(550); await w.keyboard.up(" ");
      await w.waitForFunction(() => document.querySelector("[role=dialog] textarea").value === "check the midspan too");
      assert.equal(await w.locator(".composer textarea").inputValue(), "");
      await w.close();
    }],
    ["talking", async () => {
      // Hold Space to talk. A short press is a space, at once; a hold takes that space back and writes the words where the caret is.
      const v = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      v.on("pageerror", (e) => problems.push(String(e)));
      await v.goto(at);
      await v.locator('nav button.row[aria-label^="notes ("]').click();
      const box = v.getByRole("textbox", { name: "Message notes" }), did = () => v.evaluate(() => window.calls.filter((c) => /^(voice|send)/.test(c)));
      const hold = async (ms) => { await v.keyboard.down(" "); for (let t = 0; t < ms; t += 50) { await v.waitForTimeout(50); if (t > 250) await v.keyboard.down(" "); } };
      await box.click();
      await v.keyboard.type("one two");
      await v.keyboard.press(" ");
      assert.equal(await box.inputValue(), "one two ", "a space is there at once");
      assert.deepEqual(await did(), []);
      await box.fill("before after");
      for (let i = 0; i < 6; i++) await v.keyboard.press("ArrowLeft");
      await hold(600);
      await v.getByText("Listening. Let go when you're done").waitFor();
      assert.equal(await box.inputValue(), "before after", "the held space is taken back, however often the key repeats");
      await v.keyboard.up(" ");
      await v.waitForFunction(() => document.querySelector(".composer textarea").value === "before check the midspan too after");
      assert.deepEqual(await did(), ["voice start", "voice stop true"], "nothing is sent by itself");
      await v.keyboard.type("!");
      assert.equal(await box.inputValue(), "before check the midspan too! after", "you go on after the words");
      // Esc throws it away; Claude is not stopped by it.
      await hold(600); await v.keyboard.press("Escape"); await v.keyboard.up(" ");
      await v.waitForTimeout(250);
      assert.deepEqual((await did()).slice(2), ["voice start", "voice stop false"]);
      // A message given back while you talk is not written over.
      await box.fill("mine"); await v.getByRole("button", { name: "Talk", exact: true }).click(); await v.evaluate(() => window.say.back("notes", "sent before")); await v.waitForTimeout(100);
      assert.equal(await box.inputValue(), "sent before\nmine"); await v.keyboard.press("Escape"); await v.waitForTimeout(150); assert.equal(await box.inputValue(), "sent before\nmine");
      // Nor does another box keep Esc from ending it: the group chat's, which has the caret now.
      await v.getByRole("button", { name: "Talk", exact: true }).click(); await v.getByRole("button", { name: /^Group chat/ }).first().click(); await v.getByRole("textbox", { name: "Message Group chat" }).click(); await v.keyboard.press("Escape");
      await v.waitForFunction(() => window.calls.at(-1) === "voice stop false"); await v.getByRole("textbox", { name: "Message Group chat" }).waitFor(); await v.keyboard.press("Escape"); await box.waitFor();
      await box.fill("before check the midspan too! after"); await v.evaluate(() => window.calls.splice(window.calls.length - 4));
      // Also when you clicked something else since; the panel beside the chat stays.
      await v.getByRole("button", { name: "Talk", exact: true }).click(); await v.getByRole("button", { name: /^Files/ }).click(); await v.keyboard.press("Escape");
      await v.waitForFunction(() => window.calls.at(-1) === "voice stop false"); await v.getByRole("region", { name: "Beside the chat" }).waitFor();
      assert.equal((await did()).filter((c) => c.startsWith("voice")).length, 6);
      await v.evaluate(() => window.calls.splice(window.calls.length - 2)); await v.getByRole("button", { name: /^Files/ }).click();
      assert.equal(await box.inputValue(), "before check the midspan too! after");
      // Another session while it listens: the words go to the one you talked to.
      await box.fill(""); await hold(500);
      await v.keyboard.up(" "); await v.locator('nav button.row[aria-label^="footbridge ("]').click();
      await v.waitForTimeout(300);
      assert.equal(await v.getByRole("textbox", { name: "Message footbridge" }).inputValue(), "");
      await v.locator('nav button.row[aria-label^="notes ("]').click();
      assert.equal(await box.inputValue(), "check the midspan too");
      // The words come while you talk, where the caret was; keys leave them alone until it's done.
      const live = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } }), at2 = (w) => live.waitForFunction((w) => document.querySelector(".composer textarea").value === w, w);
      live.on("pageerror", (e) => problems.push(String(e)));
      await live.goto(`${at}?livewords`);
      await live.locator('nav button.row[aria-label^="notes ("]').click();
      const text = live.getByRole("textbox", { name: "Message notes" });
      await text.fill("before after");
      for (let i = 0; i < 6; i++) await live.keyboard.press("ArrowLeft");
      await live.getByRole("button", { name: "Talk" }).click();
      await at2("before check after"); await at2("before check the midspan after");
      await live.keyboard.type("x");
      assert.doesNotMatch(await text.inputValue(), /x/, "typing doesn't break into it");
      assert.equal(await live.getByRole("button", { name: "Send" }).isDisabled(), true, "half a sentence can't be sent");
      await text.focus(); await live.keyboard.press("Enter");
      await at2("before check the midspan too after");
      assert.deepEqual(await live.evaluate(() => window.calls.filter((c) => /^(voice|send)/.test(c))), ["voice start", "voice stop true"], "Enter ends the talking and sends nothing");
      await live.keyboard.type("!");
      assert.equal(await text.inputValue(), "before check the midspan too! after");
      // Esc takes back also what was already there.
      await text.fill("as it was"); await live.getByRole("button", { name: "Talk" }).click();
      await at2("as it was check"); await live.keyboard.press("Escape");
      await at2("as it was");
      // Linux doesn't answer: it says so while you talk, stops listening, and the text stays.
      await live.goto(`${at}?nolinux`);
      await live.locator('nav button.row[aria-label^="notes ("]').click();
      await text.fill("typed"); await live.getByRole("button", { name: "Talk" }).click();
      await live.getByText("Linux isn't answering").waitFor();
      assert.equal(await live.getByRole("button", { name: "Talk" }).getAttribute("aria-pressed"), "false");
      assert.equal(await text.inputValue(), "typed");
      await live.close();
      // Sent: it is in the chat before Claude has written it down; one that fails is taken out again and stays in the box.
      await box.fill("slow one"); await v.keyboard.press("Enter");
      await v.locator(".you[data-going]", { hasText: "slow one" }).waitFor({ timeout: 300 });
      await v.locator(".you:not([data-going])", { hasText: "slow one" }).waitFor();
      assert.equal(await v.locator(".you", { hasText: "slow one" }).count(), 1, "it stands there once");
      await box.fill("this will fail"); await v.keyboard.press("Enter");
      await v.getByRole("alert").waitFor();
      assert.equal(await v.locator(".you", { hasText: "this will fail" }).count(), 0);
      assert.equal(await box.inputValue(), "this will fail");
      await v.close();
    }],
    ["overview", async () => {
      // A wide window: what runs, what changed and what you asked stand beside the chat; what you asked takes you there.
      const o = await browser.newPage({ colorScheme, viewport: { width: 1600, height: 900 } });
      o.on("pageerror", (e) => problems.push(String(e)));
      await o.goto(`${at}?busy`);
      await o.locator('nav button.row[aria-label^="footbridge ("]').click();
      const over = o.getByRole("complementary", { name: "Overview" });
      await over.getByText("2 subagents, 1 workflow, 3 commands").waitFor();
      assert.equal(await o.locator(".running-line").count(), 0, "not the same thing twice");
      await over.getByRole("button", { name: /^Go to: The deflection plot/ }).click();
      await o.waitForFunction(() => { const r = [...document.querySelectorAll(".you")].find((e) => e.textContent.startsWith("The deflection")).getBoundingClientRect(); return r.top > 0 && r.bottom < innerHeight; });
      // The chat moves over with what comes and goes beside it, from where it is: no jump, also when you change your mind half-way.
      await o.waitForTimeout(500);
      await o.evaluate(() => {
        window.path = [];
        const see = () => { const r = document.querySelector(".dock").getBoundingClientRect(); window.path.push([performance.now(), r.left + r.width / 2]); };
        const each = () => { const c = new MessageChannel(); c.port1.onmessage = see; c.port2.postMessage(0); if (window.path.length < 400) requestAnimationFrame(each); };
        each();
      });
      const toggle = () => o.keyboard.press("Control+i");
      await toggle(); await o.waitForTimeout(700); await toggle(); await o.waitForTimeout(120); await toggle(); await o.waitForTimeout(700);
      const path = await o.evaluate(() => window.path), xs = path.map(([, x]) => x), way = Math.max(...xs) - Math.min(...xs);
      assert.ok(way > 80, `the chat moves (${way})`);
      // The spring is never faster than 0.65% of its way in a millisecond: more than that between two pictures is a jump.
      const jumps = path.slice(1).map(([t, x], i) => [Math.round(t - path[i][0]), Math.round(x - path[i][1])]).filter(([dt, dx]) => Math.abs(dx) > way * (0.08 + 0.0075 * dt));
      assert.deepEqual(jumps, [], `[ms, px] of ${Math.round(way)}`);
      await o.locator(".running-line").waitFor();
      await o.reload();
      await o.locator(".running-line").waitFor();
      assert.equal(await over.count(), 0, "it stays off after a reload");
      // Too narrow: no button for it.
      await o.setViewportSize({ width: 1100, height: 800 });
      await o.getByRole("button", { name: /^Overview/ }).waitFor({ state: "detached" });
      await o.close();
    }],
    ["switching", async () => {
      // Back to a chat you looked at: it is there in the next picture, and what was written since comes after it.
      const k = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      k.on("pageerror", (e) => problems.push(String(e)));
      await k.goto(`${at}?away`);
      const go = (n) => k.locator(`nav button.row[aria-label^="${n} ("]`).click();
      await go("footbridge"); await k.getByText("Found it.").waitFor();
      await go("notes"); await k.getByRole("log", { name: /notes/ }).getByText("Found it.").waitFor();
      const there = await k.evaluate(() => new Promise((r) => {
        [...document.querySelectorAll("nav button.row")].find((e) => e.getAttribute("aria-label").startsWith("footbridge (")).click();
        requestAnimationFrame(() => r([document.querySelector("[role=log]").getAttribute("aria-label"), document.querySelectorAll(".talk .turn").length, document.querySelectorAll(".bone").length]));
      }));
      assert.match(there[0], /footbridge/); assert.ok(there[1] > 5 && there[2] === 0, `no empty chat in between: ${there}`);
      await k.getByText("Written while you were away.").waitFor();
      assert.equal(await k.getByText("Found it.").count(), 1);
      assert.ok((await k.evaluate(() => window.turned)).at(-1).startsWith("footbridge 1,"), "only what is new is asked for");
      assert.equal(await k.getByRole("region", { name: "Beside the chat" }).count(), 0, "nothing opens by itself for it");
      await k.close();
    }],
    ["place", async () => {
      // Where you were in a chat is where you come back to; what came meanwhile has a line over it.
      for (const [size, much] of [["0.9", 24], ["1", 1]]) {
        const k = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
        k.on("pageerror", (e) => problems.push(String(e)));
        await k.goto(`${at}?away=${much}`);
        await k.evaluate((z) => (document.documentElement.style.zoom = z), size);
        const go = (n) => k.locator(`nav button.row[aria-label^="${n} ("]`).click();
        const seen = () => k.evaluate(() => { const b = document.querySelector("[role=log]"), y = b.getBoundingClientRect().top; const e = [...b.querySelectorAll(".turn")].find((x) => x.getBoundingClientRect().bottom > y); return [e.dataset.key, Math.round(e.getBoundingClientRect().top - y), Math.round(b.scrollHeight - b.scrollTop - b.clientHeight)]; });
        // A slow computer still scrolls long after the wheel was turned.
        const still = async () => { let last, same = 0; for (let i = 0; i < 60 && same < 4; i++) { await k.waitForTimeout(100); const now = String(await seen()); same = now === last ? same + 1 : 0; last = now; } };
        await go("footbridge"); await k.getByText("Found it.").waitFor(); await k.waitForTimeout(300);
        // At the end: the news with its line, from its beginning when it is more than fits.
        await go("notes"); await k.getByRole("log", { name: /notes/ }).getByText("Found it.").waitFor();
        await go("footbridge"); await k.getByText("Written while you were away.").waitFor(); await k.waitForTimeout(300);
        const line = k.getByRole("separator").filter({ hasText: "New" });
        assert.equal(await line.count(), 1);
        const y = await line.evaluate((e) => e.getBoundingClientRect().top - document.querySelector("[role=log]").getBoundingClientRect().top);
        if (much > 1) { assert.ok(y > 40 && y < 110, `the line is near the top: ${y}`); await k.getByRole("button", { name: "Latest" }).waitFor(); }
        else assert.ok((await seen())[2] < 5, "at the end when it fits");
        await k.screenshot({ path: `shots/new-${much}-${colorScheme}.png` });
        // Scrolled up: the same line at the same place, and nothing moves it.
        await k.mouse.move(700, 400); await k.mouse.wheel(0, -3000); await still(); await k.mouse.wheel(0, 170); await still();
        const was = await seen();
        await go("notes"); await k.getByRole("log", { name: /notes/ }).getByText("Found it.").waitFor();
        await go("footbridge"); await k.waitForTimeout(300); await still();
        const is = await seen();
        assert.ok(is[0] === was[0] && Math.abs(is[1] - was[1]) <= 2, `the same place: ${was} and ${is}`);
        // Also when something above it gets its height some frames later (the browser's own holding doesn't always catch that).
        await k.addStyleTag({ content: "[role=log] { overflow-anchor: none }" });
        await go("notes"); await k.getByRole("log", { name: /notes/ }).getByText("Found it.").waitFor();
        await k.evaluate(() => { const see = new MutationObserver(() => { const e = document.querySelector("[role=log][aria-label*=footbridge] .turn"); if (e) (see.disconnect(), setTimeout(() => (e.style.paddingTop = "90px"), 200)); }); see.observe(document.body, { childList: true, subtree: true, attributes: true }); });
        await go("footbridge"); await k.waitForTimeout(500); await still();
        const late = await seen();
        assert.ok(late[0] === was[0] && Math.abs(late[1] - was[1]) <= 2, `the same place, late: ${was} and ${late}`);
        await k.close();
      }
    }],
    ["between", async () => {
      const k = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      k.on("pageerror", (e) => problems.push(String(e)));
      k.on("console", (m) => m.type() === "error" && problems.push(m.text()));
      await k.goto(at);
      await k.locator('nav button.row[aria-label^="footbridge ("]').waitFor();
      await k.getByRole("button", { name: /^Group chat\./ }).click(); await k.getByText("Nothing said yet.").waitFor(); // there to write to all of them, before one has said anything
      await k.goto(`${at}/?talks`);
      await k.evaluate(() => (document.documentElement.style.zoom = "0.9"));
      const open = k.getByRole("button", { name: /^Group chat\. notes to footbridge: The tide/ });
      await open.click();
      const log = k.getByRole("log", { name: "Group chat" });
      await log.getByText("The tide is lowest").waitFor();
      assert.equal(await open.getAttribute("aria-current"), "true"); assert.equal(await k.locator("nav .rows [aria-current]").count(), 0);
      const atEnd = () => log.evaluate((b) => b.scrollHeight - b.scrollTop - b.clientHeight < 3);
      assert.ok(await atEnd(), "it opens at the end");
      await log.getByText("Waits until it is free").waitFor(); await log.getByText("Not delivered: it stayed busy").waitFor(); await log.getByTitle("Only the beginning was kept").waitFor();
      await k.waitForTimeout(400); await k.screenshot({ path: `shots/between-${colorScheme}.png` });
      const tall = () => log.locator(".talk-text", { hasText: "short spans" }).evaluate((e) => e.clientHeight);
      const was = await tall(); await log.getByRole("button", { name: "Show all" }).click(); assert.ok((await tall()) > was); await log.getByRole("button", { name: "Show less" }).click();
      await log.evaluate((b) => (b.scrollTop = b.scrollHeight)); await k.waitForTimeout(100);
      // Further up, a new one doesn't move what you read; at the end it does.
      for (let i = 0; i < 100; i++) await k.evaluate((i) => window.talk({ text: `Number ${i} of many`, from: i % 9 ? "notes" : "research" }), i);
      await log.getByText("Number 99 of many").waitFor(); assert.ok(await atEnd(), "it stays at the end");
      const top = await log.evaluate((b) => (b.scrollTop -= 700, b.scrollTop)); await k.waitForTimeout(100);
      await k.evaluate(() => window.talk({ text: "One more" }));
      await k.getByRole("button", { name: "New messages" }).click(); assert.ok(await atEnd()); assert.ok(top > 0);
      await log.evaluate((b) => (b.scrollTop = 0)); const seen = log.getByText("Number 25 of many"), y = (await seen.boundingBox()).y;
      await log.getByRole("button", { name: "Show earlier messages" }).click(); await log.getByText("Number 0 of many").waitFor(); assert.ok(Math.abs((await seen.boundingBox()).y - y) < 60, "what you read stays");
      // One session's, and to it.
      await k.getByRole("button", { name: "Whose messages: all sessions" }).click(); await k.getByRole("menuitem", { name: "shopfront" }).click();
      await k.waitForFunction(() => document.querySelectorAll(".talk-said").length === 1);
      await log.getByRole("button", { name: "@shopfront" }).click();
      await k.getByRole("textbox", { name: "Message shopfront" }).waitFor(); assert.equal(await log.count(), 0);
      await k.keyboard.press("Control+k"); await k.keyboard.type("group chat"); await k.keyboard.press("Enter"); await log.waitFor();
      await log.focus(); await k.keyboard.press("Escape"); await k.getByRole("textbox", { name: "Message shopfront" }).waitFor();
      await k.close();
    }],
    ["group", async () => {
      const k = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      k.on("pageerror", (e) => problems.push(String(e))); k.on("console", (m) => m.type() === "error" && problems.push(m.text()));
      await k.goto(`${at}/?talks`); await k.evaluate(() => (document.documentElement.style.zoom = "0.9"));
      await k.getByRole("button", { name: /^Group chat\./ }).click();
      const box = k.getByRole("textbox", { name: "Message Group chat" }), log = k.getByRole("log", { name: "Group chat" }), group = () => k.evaluate(() => window.calls.filter((c) => c.startsWith("group ")));
      const chips = () => k.locator(".group-box .chip:not(.add)").allTextContents();
      // Nobody chosen: nothing goes, whatever is pressed.
      await box.fill("Hello"); await k.keyboard.press("Enter"); assert.ok(await k.getByRole("button", { name: "Send", exact: true }).isDisabled()); assert.deepEqual(await group(), []);
      // "@" at the beginning chooses; in a sentence the name stays a word, without its "@".
      await box.fill(""); await k.keyboard.type("@foot"); await k.keyboard.press("Enter"); assert.equal(await box.inputValue(), ""); assert.ok((await chips())[0].includes("footbridge"));
      await k.keyboard.type("ask @rese"); await k.screenshot({ path: `shots/group-at-${colorScheme}.png` }); await k.keyboard.press("Tab"); await k.keyboard.type(" for the load, mail a@b.c"); assert.equal(await box.inputValue(), "ask research for the load, mail a@b.c"); assert.equal((await chips()).length, 2);
      assert.equal(await k.locator("#commands").count(), 0, "an address is no name");
      await k.getByRole("button", { name: "Send to 2 sessions" }).click();
      const mine = log.locator(".talk-you"); await mine.getByText("ask research for the load").waitFor(); assert.equal(await box.inputValue(), "");
      await k.waitForTimeout(3200); assert.equal(await mine.count(), 1, "once, also when the log has it"); assert.deepEqual(await group(), ["group footbridge,research: ask research for the load, mail a@b.c"]);
      // Backspace in the empty box takes the last one away.
      await box.focus(); await k.keyboard.press("Backspace"); assert.equal((await chips()).length, 1); await k.keyboard.press("Backspace"); assert.equal((await chips()).length, 0);
      // Everyone: how many stands there, who didn't get it is named, and the next message asks again.
      await k.keyboard.type("@every"); await k.keyboard.press("Enter"); assert.match((await chips())[0], /^Everyone \(\d+\)$/); await k.keyboard.type("Stay off the server tonight"); await k.keyboard.press("Enter");
      await mine.getByText("Not delivered: shopfront is waiting for an answer: answer its question first").waitFor(); assert.equal((await chips()).length, 0);
      // Everybody stop: one press.
      await k.getByRole("button", { name: "Stop everybody" }).click(); await mine.getByText(/^Stopped: /).waitFor(); await mine.getByText(/^Stands still, it waits for your answer: /).waitFor(); assert.match((await group()).at(-1), /: STOP$/);
      await k.waitForTimeout(500); assert.ok(await log.evaluate((b) => b.scrollHeight - b.scrollTop - b.clientHeight < 3), "what became of it is in sight"); await mine.getByText("To everyone").waitFor(); await k.screenshot({ path: `shots/group-${colorScheme}.png` });
      // Scrolled up, the fade ends where the list ends: nothing is clear again below it.
      await k.setViewportSize({ width: 1180, height: 420 }); await log.evaluate((b) => b.scrollTo(0, 0)); await k.waitForTimeout(300);
      assert.deepEqual(await log.evaluate((b) => { const f = getComputedStyle(b, "::after"); return [b.scrollHeight > b.clientHeight + 40, f.opacity, parseFloat(f.bottom) + parseFloat(getComputedStyle(b).paddingBottom)]; }), [true, "1", 0]);
      await k.screenshot({ path: `shots/group-fade-${colorScheme}.png` }); await k.setViewportSize({ width: 1180, height: 780 }); await k.waitForTimeout(200);
      const wide = () => k.evaluate(() => [...document.querySelectorAll(".pane, .talks, .group-box")].filter((e) => e.scrollWidth > e.clientWidth + 1).length);
      assert.equal(await wide(), 0); await k.setViewportSize({ width: 760, height: 560 }); await k.waitForTimeout(300); assert.equal(await wide(), 0); await k.screenshot({ path: `shots/group-small-${colorScheme}.png` });
      await k.setViewportSize({ width: 1180, height: 780 }); await k.keyboard.press("Control+k");
      const lines = (name) => k.locator("[cmdk-item]", { hasText: name });
      for (const word of ["until", "stay", "stop"]) { await k.keyboard.press("Control+a"); await k.keyboard.type(word); await k.waitForTimeout(150); assert.equal(await lines("Stop everybody").count(), 0, `"${word}" doesn't stop them all`); }
      await k.keyboard.press("Control+a"); await k.keyboard.type("between"); await lines("Group chat").waitFor();
      await k.keyboard.press("Control+,"); await k.getByRole("dialog", { name: "Settings" }).waitFor(); assert.equal(await k.locator(".find").count(), 0); await k.keyboard.press("Escape");
      // Typed while Settings still fades out: every letter stays.
      await k.keyboard.press("Control+k"); await k.keyboard.type("stop every"); await k.waitForTimeout(500); await k.keyboard.type("body"); assert.equal(await k.locator("[cmdk-input]").inputValue(), "stop everybody");
      await k.keyboard.press("Enter"); await k.waitForFunction(() => window.calls.filter((c) => c.endsWith(": STOP")).length === 2);
      // Nothing arrives: the words are back.
      await k.goto(`${at}/?talks&deaf`); await k.getByRole("button", { name: /^Group chat\./ }).click(); await box.fill("@foot"); await k.keyboard.press("Enter"); await k.keyboard.type("Are you there?"); await k.keyboard.press("Enter");
      await log.getByText(/Linux isn't answering/).waitFor(); assert.equal(await box.inputValue(), "Are you there?");
      await k.close();
    }],
    ["lost", async () => {
      // Linux doesn't answer for a while: the list and the chat stay, one line says so, and it goes when Linux is back.
      const k = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 800 } });
      await k.goto(at); await k.locator("nav button", { hasText: "footbridge" }).first().click();
      const box = k.locator(".dock").getByRole("textbox"); await box.fill("half a sentence");
      const names = () => k.locator("nav .row .name").allTextContents(), line = k.getByText("Marigold is connecting again");
      const before = await names(); assert.ok(before.length > 3);
      const lose = () => k.evaluate(() => window.say.sessions({ error: "Linux isn't answering. Windows says: the service did not respond" }));
      await lose(); await k.waitForTimeout(700); await k.evaluate(() => window.say.sessions({}));
      await k.waitForTimeout(1300); assert.equal(await line.count(), 0, "one missed answer is no news");
      await lose(); await line.waitFor(); await k.waitForTimeout(400);
      assert.deepEqual(await names(), before); assert.equal(await box.inputValue(), "half a sentence"); assert.equal(await k.getByText("Can't reach your sessions").count(), 0);
      await k.screenshot({ path: `shots/lost-${colorScheme}.png` });
      await k.evaluate(() => window.say.sessions({})); await line.waitFor({ state: "detached" });
      assert.equal(await k.locator("nav .rows[data-lost]").count(), 0); assert.equal(await box.inputValue(), "half a sentence");
      await k.close();
    }],
    ["sounds", async () => {
      const k = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      k.on("pageerror", (e) => problems.push(String(e)));
      k.on("console", (m) => m.type() === "error" && problems.push(m.text()));
      await k.goto(at);
      await k.locator('nav button.row[aria-label^="footbridge ("]').click();
      const say = async (text) => { const box = k.getByRole("textbox", { name: "Message footbridge" }); await box.fill(text); await box.press("Enter"); await k.waitForTimeout(500); };
      const heard = () => k.evaluate(() => (window.heard ?? []).splice(0));
      await say("One"); assert.deepEqual(await heard(), ["sent"]);
      await k.keyboard.press("Control+,"); await k.getByRole("switch", { name: "Sounds" }).click(); await k.waitForTimeout(200);
      await k.screenshot({ path: `shots/sounds-${colorScheme}.png` });
      await k.keyboard.press("Escape"); await say("Two"); assert.deepEqual(await heard(), []);
      for (const s of ["sent", "finished", "needs", "stopped"]) assert.equal((await k.request.get(`${at}sounds/${s}.wav`)).headers()["content-type"].split("/")[0], "audio");
      await k.close();
    }],
    ["finding", async () => {
      const k = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      k.on("pageerror", (e) => problems.push(String(e)));
      k.on("console", (m) => m.type() === "error" && problems.push(m.text()));
      // The window's clock draws the chat again each second: a search must not wait for that.
      await k.addInitScript(() => { const every = window.setInterval; window.setInterval = (f, ms, ...a) => (ms === 1000 ? 0 : every(f, ms, ...a)); });
      await k.goto(at);
      await k.evaluate(() => (document.documentElement.style.zoom = "0.9"));
      await k.locator('nav button.row[aria-label^="footbridge ("]').click(); await k.getByText("Found it.").waitFor();
      const many = Array.from({ length: 200 }, (_, i) => (i % 40 === 7 ? { kind: "you", text: `Is the **Midspan** right in run ${i}?`, cut: false, from: null } : { kind: "reply", text: i % 40 === 9 ? `The mid**span** of run ${i} is right.` : `Step ${i}\n\nwith a second line`, cut: false }));
      await k.evaluate((items) => window.say.chat({ session: "footbridge", update: { from: 0, items, earlier: true } }), many);
      await k.getByText("Step 199").waitFor();
      await k.getByRole("textbox", { name: "Message footbridge" }).fill("half a thought");
      await k.keyboard.press("Control+f");
      const field = k.getByRole("textbox", { name: "Find in the messages" });
      await field.fill("midspan");
      const says = k.getByRole("search").getByRole("status");
      // The last one, from the end of the chat; round to the first, which isn't drawn yet.
      await k.waitForFunction(() => document.querySelector("[role=search] [role=status]").textContent === "10 of 10");
      await k.getByText("Earlier messages aren't searched").waitFor();
      await field.press("Enter"); await k.waitForTimeout(300);
      assert.equal(await says.textContent(), "1 of 10");
      const marked = () => k.evaluate(() => { const r = [...(CSS.highlights.get("find-now") ?? [])][0], q = r?.getBoundingClientRect(), b = document.querySelector("[role=log]").getBoundingClientRect(); return [r?.toString(), !!q && q.top > b.top && q.bottom < b.bottom, CSS.highlights.get("find")?.size ?? 0]; });
      let m = await marked();
      assert.deepEqual(m.slice(0, 2), ["Midspan", true], "marked, and to be seen"); assert.ok(m[2] >= 1);
      await field.press("Enter"); await k.waitForTimeout(300);
      m = await marked();
      assert.deepEqual([await says.textContent(), ...m.slice(0, 2)], ["2 of 10", "midspan", true], "also where a part of it is bold");
      await k.screenshot({ path: `shots/find-${colorScheme}.png` });
      await field.press("Shift+Enter"); assert.equal(await says.textContent(), "1 of 10");
      await field.fill("nowhere to be found"); await k.getByText("Not found").waitFor();
      await field.fill("run 47");
      await k.waitForFunction(() => { const r = [...(CSS.highlights.get("find-now") ?? [])][0], q = r?.getBoundingClientRect(), b = document.querySelector("[role=log]").getBoundingClientRect(); return r?.toString() === "run 47" && q.top > b.top && q.bottom < b.bottom; }, null, { timeout: 3000 });
      await k.waitForTimeout(300); // It looks again for two frames.
      const y = await k.evaluate(() => document.querySelector("[role=log]").scrollTop);
      await field.press("Escape");
      assert.equal(await k.getByRole("search").count(), 0);
      assert.deepEqual(await k.evaluate(() => [document.querySelector("[role=log]").scrollTop, CSS.highlights.size, document.activeElement.matches(".composer textarea")]), [y, 0, true], "you stay where you are, and write on where you wrote");
      assert.equal(await k.getByRole("textbox", { name: "Message footbridge" }).inputValue(), "half a thought");
      await k.close();
    }],
    ["states", async () => {
      // An error is not a tick; nothing new for a while has its own words.
      const k = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      k.on("pageerror", (e) => problems.push(String(e)));
      await k.goto(at); await k.locator("nav button.row").first().waitFor();
      await k.evaluate(() => { document.documentElement.style.zoom = "0.9"; const o = { work: { helpers: [], flows: [{ id: "f", name: "check", summary: "", started: 1, ended: Date.now(), outcome: "failed", phases: [] }], jobs: [] } }; window.say.sessions({ rows: window.say.rows.map((r) => r.name === "notes" ? { ...r, failed: true, note: "rate_limit" } : r.name === "footbridge" ? { ...r, ...o, activity: "Thinking…", since_ms: Date.now() - 300_000 } : r) }); });
      const row = (n) => k.locator(`nav button.row[aria-label^="${n} ("]`);
      await row("notes").getByText("Stopped with an error: rate limit").waitFor();
      assert.equal(await row("notes").locator("[data-failed]").count(), 1);
      await row("footbridge").getByText("No new step for a while").waitFor();
      await row("footbridge").click();
      await k.locator(".talk").getByText("No new step for a while").waitFor();
      assert.equal(await k.locator(".talk .dots[data-still] i").evaluate((e) => getComputedStyle(e).animationName), "none");
      await k.screenshot({ path: `shots/states-${colorScheme}.png` });
      // What it just did comes first, and in a line that changed the part that is new.
      await k.keyboard.press("Control+.");
      const side = k.getByRole("region", { name: "Beside the chat" });
      await side.getByRole("button", { name: /Show another file/ }).click(); await k.getByRole("menuitem", { name: "All changes" }).click();
      const files = side.getByRole("region", { name: "Changed files" });
      await files.getByText("&i in &free", { exact: true }).waitFor();
      assert.equal(await side.getByRole("button", { name: "Since your last message" }).getAttribute("aria-pressed"), "true");
      assert.equal(await files.getByRole("button", { name: "solver.rs" }).count(), 0);
      assert.deepEqual(await files.locator("mark").allTextContents(), ["i in 0..n", "&i in &free"]);
      await k.screenshot({ path: `shots/lately-${colorScheme}.png` });
      await side.getByRole("button", { name: "Whole conversation" }).click();
      await files.getByRole("button", { name: "solver.rs" }).waitFor();
      await k.close();
    }],
    ["turning", async () => {
      // Closed while it still comes in: it turns round where it is, and never moves on into the window first.
      const k = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 820 } });
      k.on("pageerror", (e) => problems.push(String(e)));
      await k.goto(at); await k.locator("nav button.row").first().waitFor();
      await k.evaluate(() => document.documentElement.style.setProperty("--k", "3"));
      const film = (what) => k.evaluate((what) => new Promise((done) => {
        const at = [], t0 = performance.now();
        let closed = 0;
        const look = () => {
          const e = document.querySelector(what), t = performance.now() - t0;
          if (e) at.push([closed ? 1 : 0, e.getBoundingClientRect().left, Number(getComputedStyle(e).opacity)]);
          if (e && !closed && t > 150) { closed = 1; document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); }
          if ((closed && !e) || t > 5000) return done(at);
          requestAnimationFrame(look);
        };
        look();
      }), what);
      await k.locator("nav .sub").first().click();
      const drawer = await film(".drawer");
      const [came, went] = [drawer.filter((x) => !x[0]), drawer.filter((x) => x[0])];
      assert.ok(came.length > 2 && went.length > 2, `seen both ways: ${came.length}, ${went.length}`);
      assert.ok(came.at(-1)[1] > 560, "it was still on its way");
      went.slice(1).forEach((x, i) => assert.ok(x[1] >= went[i][1] - 0.5, `it goes only outwards: ${went.map((y) => Math.round(y[1]))}`));
      await k.keyboard.press("Control+,");
      const dialog = (await film(".dialog")).filter((x) => x[0]);
      dialog.slice(1).forEach((x, i) => assert.ok(x[2] <= dialog[i][2] + 0.02, "it only fades"));
      await k.close();
    }],
    ["chat", async () => {
    const page = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 820 }, deviceScaleFactor: 1.5 });
    page.on("pageerror", (e) => problems.push(String(e)));
    page.on("console", (m) => m.type() === "error" && problems.push(m.text() + " " + m.location().url));
    const settled = () => page.evaluate(() => Promise.all(document.getAnimations().filter((a) => a.effect.getTiming().iterations !== Infinity).map((a) => a.finished.catch(() => {}))));
    const focused = () => page.evaluate(() => { const e = document.activeElement; return e.closest(".xterm") ? "shell" : e.closest(".composer") ? "composer" : e.getAttribute("aria-label") ?? e.tagName; });
    const focusIs = async (want, why) => { for (let i = 0; i < 20 && (await focused()) !== want; i++) await page.waitForTimeout(25); assert.equal(await focused(), want, why); };
    const shot = async (n) => (await settled(), page.screenshot({ path: `shots/${n}-${colorScheme}.png` }));
    const calls = () => page.evaluate(() => window.calls);
    await page.goto(`${at}`);

    // Nothing chosen before: the session that waits on you, with its question as buttons.
    await page.getByRole("heading", { name: "shopfront" }).first().waitFor();
    await page.getByRole("region", { name: "shopfront needs you" }).waitFor();
    await page.getByRole("textbox").fill("hello");
    assert(await page.getByRole("button", { name: "Send" }).isDisabled(), "no message while a question is open");
    await shot("question");
    // The words of an answer have the colour of their button: grey on yellow can't be read.
    assert.ok(await page.locator(".choices .btn .answer").evaluateAll((all) => all.length > 0 && all.every((e) => getComputedStyle(e).color === getComputedStyle(e.closest(".btn")).color && getComputedStyle(e).fontSize === "16px")), "the answers can be read");
    await page.getByRole("button", { name: /^1\s*Yes$/ }).click();
    await page.getByRole("region", { name: "shopfront needs you" }).waitFor({ state: "detached" });
    assert((await calls()).includes("answer shopfront 0"));
    await focusIs("composer", "after an answer");

    await page.keyboard.press("Control+k");
    await page.getByPlaceholder("Search sessions, files and actions").fill("foot");
    await page.getByRole("option", { name: /footbridge/ }).and(page.locator("[data-selected=true]")).waitFor();
    await shot("palette");
    await page.keyboard.press("Enter");
    await page.getByRole("heading", { name: "footbridge" }).waitFor();
    await page.getByText("Found it.").waitFor();
    await focusIs("composer", "a session picked in the palette: type at once");
    await page.keyboard.press("Control+k");
    await page.getByPlaceholder("Search sessions, files and actions").waitFor();
    await page.keyboard.press("Escape");
    await focusIs("composer", "palette closed: back to where you were");
    await shot("chat");

    // At the end of the chat: what you open stays under the pointer, it does not slide away to the new end.
    const last = page.getByRole("button", { name: /used 1 other tool/ });
    const y = () => last.evaluate((e) => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(Math.round(e.getBoundingClientRect().y))))));
    await page.evaluate(() => document.querySelector("[role=log]").scrollTo(0, 1e9));
    const stood = await y();
    await last.click();
    assert.equal(await y(), stood, "opened steps stay where they are");
    await last.click();
    assert.equal(await y(), stood, "and when closed again");

    // The line between two steps goes on past what is open between them.
    await page.locator("[role=log] .fold:has(.kinds)").first().click();
    const pair = page.locator(".steps:has(.step + .step)").first();
    const reach = () => pair.evaluate((s) => { const [a, b] = s.querySelectorAll(":scope > .step"), l = getComputedStyle(a, "::before"), k = (e) => e.querySelector(".kind").getBoundingClientRect(), z = a.getBoundingClientRect().height / a.offsetHeight, top = a.getBoundingClientRect().top + parseFloat(l.top) * z; return [top - k(a).bottom, k(b).top - top - parseFloat(l.height) * z, a.offsetHeight]; });
    await pair.locator(".step .fold").first().click();
    await page.waitForTimeout(700);
    const line = await reach();
    assert.ok(line[2] > 60, `a step is open: ${line}`);
    assert.ok(line[0] >= 0 && line[0] < 4 && line[1] >= 0 && line[1] < 4, `the line reaches from one picture to the next: ${line}`);
    await shot("steps");
    await pair.locator(".step .fold").first().click();
    await page.locator("[role=log] .fold:has(.kinds)").first().click();

    // Tool calls unfold: the group, then one call with its change.
    await page.getByRole("button", { name: /Ran 1 command, edited 1 file, read 1 file/ }).click();
    await page.getByRole("button", { name: /^Edited solver\.rs/ }).click();
    await page.getByText("nodes.len() - fixed.len()").waitFor();
    await shot("tools");

    const box = page.getByRole("textbox", { name: "Message footbridge" });
    await box.fill("line one");
    await box.press("Shift+Enter");
    await box.pressSequentially("line two");
    assert.equal(await box.inputValue(), "line one\nline two");
    await box.press("Enter");
    await page.getByRole("log").getByText("line two").waitFor();
    assert.equal(await box.inputValue(), "", "sent: the box is empty");
    await box.fill("fail");
    await box.press("Enter");
    await page.getByRole("alert").waitFor();
    assert.equal(await box.inputValue(), "fail", "not sent: the text stays");
    await page.getByRole("button", { name: "Dismiss" }).click();
    await focusIs("composer", "error dismissed");
    await page.getByRole("button", { name: "Stop footbridge" }).click();
    await focusIs("composer", "stopped: the next words go into the box");
    await page.getByRole("link", { name: "beam notes" }).click();
    assert.deepEqual((await calls()).slice(-2), ["interrupt footbridge", "open https://example.com"]);

    // A file opens beside the chat: from its tool row, from its name in a reply, from the list.
    const side = page.getByRole("region", { name: "Beside the chat" });
    await page.getByRole("button", { name: "Show solver.rs beside the chat" }).last().click();
    await side.getByText("Displacement of every node").waitFor();
    await shot("side-code");
    await page.getByRole("log").getByRole("button", { name: "plot.rs" }).first().click();
    await side.getByText("pub fn plot()").waitFor();
    assert((await calls()).includes("show /home/me/Projects/footbridge/src/plot.rs"), "a bare name means the file of this chat");
    await page.getByRole("button", { name: /Deflection before and after/ }).click();
    await page.frameLocator("iframe").getByRole("heading", { name: "Deflection before and after" }).waitFor();
    await shot("side-page");
    await side.getByRole("button", { name: "Code" }).click();
    await side.getByText("The support no longer moves.").waitFor();
    await side.getByRole("button", { name: "Open on claude.ai" }).click();
    assert.equal((await calls()).at(-1), "open https://claude.ai/artifact/abc");
    await side.getByRole("button", { name: /Show another file/ }).click();
    await page.getByRole("menuitem", { name: "solver.rs" }).waitFor();
    await shot("side-list");
    await page.getByRole("menuitem", { name: "solver.rs" }).click();
    await side.getByText("Displacement of every node").waitFor();

    // Every change of this chat, file by file; a name opens the file.
    await side.getByRole("button", { name: /Show another file/ }).click();
    await page.getByRole("menuitem", { name: "All changes" }).click();
    await side.getByRole("region", { name: "Changed files" }).getByText("for &i in &free").waitFor();
    assert.match(await side.textContent(), /2 files changed.*plot\.rs\+1 −1.*solver\.rs\+1 −1/s);
    await shot("side-changes");
    await side.getByRole("button", { name: "solver.rs", exact: true }).click();
    await side.getByText("Displacement of every node").waitFor();

    // Your own terminal: it keeps its keys, its text, and fills the width.
    await page.keyboard.press("Control+`");
    const term = page.getByRole("region", { name: "Terminal", exact: true });
    await term.locator(".xterm").waitFor();
    await focusIs("shell", "you opened it, so it has the keyboard");
    for (const go of [() => page.getByRole("button", { name: /^notes/ }).click(), async () => page.keyboard.press(`Control+${1 + await page.locator("nav section button").evaluateAll((all) => all.findIndex((b) => b.textContent.includes("footbridge")))}`)]) {
      await go();
      await focusIs("composer", "another session: what you type next is for Claude, not for the shell");
    }
    await page.getByRole("heading", { name: "footbridge" }).waitFor();
    assert(!(await calls()).some((c) => c.startsWith("type ")), "nothing reached the shell");
    await term.locator(".xterm").click();
    await page.keyboard.type("ls -la");
    await page.keyboard.press("Control+b");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => window.calls.includes("type \r"));
    const typed = (await calls()).filter((c) => c.startsWith("type ")).map((c) => c.slice(5)).join("");
    assert.equal(typed, "ls -la\u0002\r", "Ctrl+B went to the shell, not to the sidebar");
    await page.getByRole("button", { name: "Fold the sidebar (Ctrl+B)" }).waitFor();
    const wide = await page.evaluate(() => { const t = document.querySelector(".xterm-screen"), p = document.querySelector("[aria-label=Terminal]"); return (t.getBoundingClientRect().width + 24) / p.clientWidth; }); // 24 = the pane's own margin
    assert(wide > 0.95 && wide <= 1, `the terminal fills its pane: ${wide}`);
    assert.equal(await side.count(), 0, "beside the chat there is one thing at a time");
    await shot("terminal");
    await page.getByRole("tab", { name: "footbridge's screen" }).click();
    await page.getByText("running 72 tests").waitFor();
    const read = () => page.evaluate(() => { const pre = document.querySelector("[aria-label*=read-only] pre"), box = pre.parentElement; return { over: box.scrollWidth - box.clientWidth, size: parseFloat(getComputedStyle(pre).fontSize) }; });
    const near = await read();
    assert(near.over <= 0 && near.size === 13, `too narrow for its 120 columns: it wraps, in letters that can be read: ${JSON.stringify(near)}`);
    await page.setViewportSize({ width: 2300, height: 820 });
    let far;
    for (let i = 0; i < 20 && (!far || far.over > 0); i++) { await page.waitForTimeout(100); far = await read(); }
    assert(far.over <= 0 && far.size >= 11 && far.size <= 14, `wide enough: as it is, scaled to fit: ${JSON.stringify(far)}`);
    await page.setViewportSize({ width: 1280, height: 820 });
    await shot("claude-screen");
    await page.getByRole("tab", { name: "Your terminal" }).click();
    // Chosen already: the click goes into it. And not into the next session's: what is typed there is a message.
    await page.locator(".composer textarea").focus(); await page.getByRole("tab", { name: "Your terminal" }).click();
    assert.ok(await page.evaluate(() => document.activeElement.matches(".xterm-helper-textarea")));
    await page.locator(".xterm-helper-textarea").press("Control+d");
    await page.getByRole("button", { name: "Start again" }).click();
    await page.getByRole("button", { name: "Start again" }).waitFor({ state: "detached" });
    await page.keyboard.press("Control+`");
    await term.waitFor({ state: "detached" });
    await focusIs("composer", "terminal hidden");

    // Narrow: the panel covers the chat; nothing is wider than the window.
    await page.getByRole("log").getByRole("button", { name: "plot.rs" }).first().click();
    for (const width of [520, 760, 944, 1280]) {
      await page.setViewportSize({ width, height: 700 });
      await settled();
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0, `no sideways scroll at ${width}`);
      if (width < 1280) await shot(`narrow-${width}`);
      const covered = await page.evaluate(() => !!document.querySelector("[inert] .composer"));
      assert.equal(covered, width < 900, `at ${width} the panel ${width < 900 ? "covers" : "is beside"} the chat`);
      if (covered) for (let i = 0; i < 14; i++) { await page.keyboard.press("Tab"); assert.notEqual(await focused(), "composer", "what is covered can't be reached"); }
    }
    await page.setViewportSize({ width: 520, height: 700 });
    await side.getByRole("button", { name: "Close" }).focus();
    await page.keyboard.press("Escape");
    await side.waitFor({ state: "detached" });
    await page.setViewportSize({ width: 1280, height: 700 });
    await page.evaluate(() => window.say.chat({ session: "footbridge", update: { from: 0, earlier: false, items: [{ kind: "reply", cut: false, text: "هذا سطر بالعربية.\n\nAn English line.\n\n- بند أول `x.y`\n\n```rust\nlet n = 1;\n```" }] } }));
    await page.getByText("An English line.").waitFor();
    assert.deepEqual(await page.evaluate(() => [".prose p:nth-of-type(1)", ".prose p:nth-of-type(2)", ".prose ul", ".prose .block", ".prose li code"].map((q) => getComputedStyle(document.querySelector(q)).direction)), ["rtl", "ltr", "rtl", "ltr", "ltr"], "each block in its own direction");
    await shot("arabic");
    await page.keyboard.press("Control+b");
    await page.getByRole("button", { name: /research \(Gemini\)/ }).click();
    // Gemini's conversation is a chat like Claude's, read from agy's own transcript, with its model by name.
    await page.getByText("The 2019 field study is the one to trust", { exact: false }).waitFor();
    await page.locator("header.head").getByText("Gemini 4 Neon").waitFor();
    await shot("rail-gemini");
    // Its model is a button too, and nothing is left standing in the chat as on its way: Gemini doesn't write a command down.
    await page.locator("header.head").getByRole("button", { name: "Gemini 4 Neon. Change the model" }).click();
    await page.waitForFunction(() => window.calls.some((c) => c === "send research /model"));
    assert.equal(await page.locator(".you", { hasText: "/model" }).count(), 0, "no message on its way");
    // Its menu opens a moment later, and nothing can be sent until it is closed.
    const itsMenu = page.getByRole("region", { name: /^Menu open in/ });
    await itsMenu.waitFor();
    const toIt = page.getByRole("textbox", { name: "Message Research" });
    await toIt.fill("/config"); await toIt.press("Enter");
    assert.equal(await toIt.inputValue(), "/config", "over an open menu nothing is sent, and the text stays");
    assert.ok(!(await page.evaluate(() => window.calls.includes("send research /config"))));
    await itsMenu.getByRole("button", { name: /^Close/ }).click();
    await itsMenu.waitFor({ state: "detached" });
    // Its own commands behind "/", sent the same way; a "!" is a message there.
    await toIt.fill("/");
    await page.getByRole("option", { name: /^\/resume/ }).waitFor();
    await page.getByRole("option", { name: /^\/tide-tables/ }).waitFor();
    assert.equal(await page.getByRole("option", { name: /^\/(recap|advisor|beam-notes)/ }).count(), 0, "none of Claude's");
    await toIt.fill("/config");
    await toIt.press("Enter");
    await page.waitForFunction(() => window.calls.some((c) => c === "send research /config"));
    assert.equal(await page.locator(".you", { hasText: "/config" }).count(), 0, "and no message either");
    await page.keyboard.press("Control+`");
    await page.getByRole("tab", { name: "research's screen" }).click();
    await page.getByRole("tab", { name: "research's screen", selected: true }).waitFor();

    }],
    ["commands", async () => {
    // Commands: a list while you type "/", what it does under it, and what came of it in the chat.
    {
      const cmd = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 820 }, deviceScaleFactor: 1.5 });
      cmd.on("pageerror", (e) => problems.push(String(e)));
      cmd.on("console", (m) => m.type() === "error" && problems.push(m.text()));
      cmd.setDefaultTimeout(6000);
      const did = () => cmd.evaluate(() => window.calls);
      const pic = async (n) => (await cmd.evaluate(() => Promise.all(document.getAnimations().filter((a) => a.effect.getTiming().iterations !== Infinity).map((a) => a.finished.catch(() => {})))), cmd.screenshot({ path: `shots/${n}-${colorScheme}.png` }));
      await cmd.goto(`${at}`);
      await cmd.locator('nav button[aria-label^="notes"]').click();
      const say = cmd.locator(".composer textarea");
      await say.pressSequentially("/");
      await cmd.getByRole("option", { name: /^\/model/ }).and(cmd.locator("[data-selected=true]")).waitFor();
      await cmd.getByRole("option", { name: /beam-notes/ }).waitFor({ state: "attached" });
      assert.equal(await cmd.getByRole("option", { name: /deploy-check/ }).count(), 0, "a skill that is off is not offered");
      assert.match(await say.evaluate((e) => document.getElementById(e.getAttribute("aria-activedescendant"))?.textContent ?? ""), /^\/model/, "a screen reader hears the chosen one");
      await pic("commands");
      await cmd.keyboard.press("ArrowUp");
      assert(await cmd.locator("[cmdk-item][data-selected=true]").evaluate((e) => { const r = e.getBoundingClientRect(), l = e.closest("[cmdk-list]").getBoundingClientRect(); return r.top >= l.top && r.bottom <= l.bottom; }), "the arrows keep the chosen one in view");
      await say.pressSequentially("cont");
      await cmd.keyboard.press("Enter");
      assert.equal(await say.inputValue(), "/context ", "Enter finishes the name");
      assert(!(await did()).some((c) => c.startsWith("send")), "and sends nothing yet");
      await cmd.getByText("What fills the context").waitFor();
      await cmd.keyboard.press("Enter");
      await cmd.locator(".you code", { hasText: "/context" }).waitFor();
      await cmd.locator(".talk [role=status]").getByText("Running").waitFor();
      await cmd.getByText("Free space: 330.2k").waitFor();
      assert.equal(await cmd.locator(".you code").count(), 1, "the command stands there once");
      await cmd.locator(".talk [role=status]").waitFor({ state: "detached" });
      await pic("command-said");
      // Esc puts the list away; a whole name goes at once with Enter.
      await say.fill("/remote-control");
      await cmd.locator(".commands").waitFor();
      await cmd.keyboard.press("Escape");
      await cmd.locator(".commands").waitFor({ state: "detached" });
      await cmd.keyboard.press("Enter");
      await cmd.getByRole("link", { name: /claude.ai\/code\/session/ }).waitFor();
      await say.fill("/nope");
      await cmd.keyboard.press("Enter");
      await cmd.getByText("Claude doesn't know this command.").waitFor();
      // The shell.
      await say.fill("! git status");
      await cmd.getByText("Runs in the shell, in ~/Projects/notes. Claude reads what comes out.").waitFor();
      assert(await say.evaluate((e) => getComputedStyle(e).fontFamily.includes("ono")), "a command has the letters of one");
      await pic("shell");
      await cmd.keyboard.press("Enter");
      await cmd.getByRole("button", { name: "Stop notes" }).waitFor();
      await cmd.getByText("modified: src/plot.rs").waitFor();
      await say.fill("! sleep 30");
      await cmd.keyboard.press("Enter");
      await cmd.locator(".talk [role=status]").getByText("Running").waitFor();
      await cmd.getByRole("button", { name: "Stop notes" }).click();
      await cmd.getByText("Stopped.").waitFor();
      await cmd.locator(".talk [role=status]").waitFor({ state: "detached" });
      await pic("shell-said");
      // A menu: its choices are buttons, and nothing is sent while it is open.
      await say.fill("/model");
      await cmd.keyboard.press("Enter");
      const menu = cmd.getByRole("region", { name: "Menu open in notes" });
      await menu.waitFor();
      await cmd.getByText("Its menu is open below.").waitFor();
      assert.deepEqual(await cmd.locator(".you").evaluateAll((all) => all.slice(-2).map((e) => e.textContent)), ["! sleep 30", "/model"], "what was stopped keeps its place");
      assert.equal(await say.getAttribute("placeholder"), "Choose something above, or close it");
      const before = (await did()).length;
      await say.fill("hello");
      await cmd.keyboard.press("Enter");
      assert.equal((await did()).length, before, "nothing is typed into a menu");
      await say.fill("");
      await pic("menu");
      await menu.getByText("Only for this session").click();
      await menu.getByRole("button", { name: /^Sonnet/ }).click();
      await menu.waitFor({ state: "detached" });
      assert((await did()).includes("choose notes 3 true"));
      await cmd.getByText("Set model to Sonnet 5.5 for this session").waitFor();
      // One without numbers: its screen, and its keys, from the keyboard at once.
      await say.fill("/effort");
      await cmd.keyboard.press("Enter");
      await menu.waitFor();
      await cmd.waitForFunction(() => document.activeElement?.closest(".ask pre"));
      await cmd.keyboard.press("ArrowRight");
      await cmd.keyboard.press("ArrowRight");
      await menu.getByText("Now: xhigh").waitFor();
      await menu.getByRole("button", { name: "Adjust: left" }).click();
      await menu.getByText("Now: high", { exact: false }).waitFor();
      await pic("menu-keys");
      await menu.getByRole("button", { name: "Save" }).click();
      await menu.waitFor({ state: "detached" });
      await cmd.waitForFunction(() => document.activeElement?.closest(".composer"));
      await say.fill("/usage");
      await cmd.keyboard.press("Enter");
      await menu.waitFor();
      await pic("menu-screen");
      await cmd.setViewportSize({ width: 520, height: 420 });
      await cmd.waitForTimeout(150);
      assert(await cmd.evaluate(() => document.querySelector(".dock").getBoundingClientRect().bottom <= innerHeight && document.querySelector(".dock").getBoundingClientRect().top >= 0), "a small window holds it");
      await pic("menu-small");
      await cmd.keyboard.press("Escape");
      await menu.waitFor({ state: "detached" });
      assert((await did()).includes("close notes"));
      await cmd.getByText("Closed.").waitFor();
      // It leaves nothing written, and keeps its place all the same.
      await say.fill("and now?");
      await cmd.keyboard.press("Enter");
      await cmd.locator(".you", { hasText: "and now?" }).waitFor();
      assert.deepEqual(await cmd.locator(".you").evaluateAll((all) => all.slice(-2).map((e) => e.textContent)), ["/usage", "and now?"]);
      await cmd.getByText("Closed.").waitFor();
      // What isn't in the list is sent as it was typed, though a skill has the word in it.
      await say.fill("/help");
      await cmd.locator(".commands").waitFor();
      assert.equal(await cmd.locator(".commands [data-selected=true]").count(), 0, "nothing is marked that Enter would not take");
      await cmd.keyboard.press("Enter");
      await cmd.waitForFunction(() => window.calls.includes("send notes /help"));
      await cmd.setViewportSize({ width: 1674, height: 1066 });
      // A menu from the queue opens when it opens: not in the middle of a sentence.
      await cmd.locator('nav button[aria-label^="footbridge"]').click();
      await cmd.getByRole("heading", { name: "footbridge" }).waitFor();
      await say.pressSequentially("half a sen");
      // A question of Claude's that Marigold doesn't know, and whose last line names only Enter: the second line can be reached too.
      await cmd.evaluate(() => window.say.menu({ session: "footbridge", menu: { text: "Something new?\n\n❯ No, exit\n  Yes, go on", hint: "enter to confirm · esc to cancel", question: null } }));
      await cmd.getByRole("button", { name: "Move: Down" }).click();
      await cmd.waitForFunction(() => window.calls.some((c) => c === "key footbridge down"));
      await cmd.evaluate(() => window.say.menu({ session: "footbridge", menu: { text: "Settings", hint: "esc to close", question: null } }));
      await cmd.getByRole("region", { name: "Menu open in footbridge" }).waitFor();
      await say.pressSequentially("tence");
      assert.equal(await say.inputValue(), "half a sentence");
      await say.fill("");
      await cmd.evaluate(() => window.say.menu({ session: "footbridge", menu: null }));
      await say.fill("/co");
      await cmd.locator(".commands").waitFor();
      await pic("commands-wide");
      // Not for Gemini, and not in a sentence.
      await say.fill("/home/me/notes.md is wrong");
      assert.equal(await cmd.locator(".commands, .says").count(), 0, "a path is not a command");
      await cmd.close();
    }

    }],
    ["question", async () => {
    // The next question in the same words: its buttons work, it says so, and a double click doesn't answer it.
    for (const how of ["stands", "another"]) {
      const same = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 700 } });
      same.on("pageerror", (e) => problems.push(String(e)));
      await same.goto(`${at}?${how}`);
      await same.locator('nav button[aria-label^="shopfront"]').click();
      const card = same.getByRole("region", { name: "shopfront needs you" }), yes = card.locator(".choices button").first();
      await yes.dblclick();
      await card.getByText("It asks the same again").waitFor({ timeout: 3000 });
      const count = () => same.evaluate(() => window.calls.filter((c) => c === "answer shopfront 0").length);
      assert.equal(await count(), 1, `${how}: one answer for a double click`);
      await yes.click({ timeout: 3000 }); // waits until it is enabled
      assert.equal(await count(), 2, `${how}: it can be answered`);
      await same.close();
    }
    // One question must never hide its answers, however long it is and however small the window.
    const edge = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 700 } });
    edge.on("pageerror", (e) => problems.push(String(e)));
    const pick = (name) => edge.locator(`nav button[aria-label^="${name}"]`).click();
    await edge.goto(`${at}`);
    await pick("footbridge");
    await edge.getByText("Found it.").waitFor();
    const ask = (more) => edge.evaluate((more) => {
      window.say.sessions({ rows: window.say.rows.map((r) => (r.name === "footbridge" ? { ...r, status: "waiting", activity: "Allow Edit?" } : r)) });
      window.say.question({ session: "footbridge", question: { text: `Edit file\n\n${"    let free = 1;\n".repeat(more)}\nDo you want to make this edit?`, pointer: 0, anchor: "x", choices: [["1", "Yes", ""], ["2", "Yes, allow all edits during this session", "shift+tab"], ["3", "No, and tell Claude what to do differently", ""]].map(([key, label, detail]) => ({ key, label, detail })) } });
    }, more);
    const sizes = [[1180, 700], [1180, 561], [1180, 560], [520, 420]].flatMap(([w, h]) => [1, 60].map((lines) => [w, h, lines, false]));
    for (const [width, height, lines, bad] of [...sizes, [1180, 700, 60, true], [1180, 600, 60, true]]) {
      await edge.setViewportSize({ width, height });
      if (bad && !(await edge.getByRole("alert").count())) {
        await edge.evaluate(() => (window.say.question({ session: "footbridge", question: null }), window.say.sessions({})));
        await edge.getByRole("textbox", { name: "Message footbridge" }).fill("this will fail");
        await edge.keyboard.press("Enter");
        await edge.getByRole("alert").waitFor();
      }
      await ask(lines);
      await edge.getByRole("region", { name: "footbridge needs you" }).waitFor();
      const look = () => edge.evaluate(() => { const a = document.querySelector(".ask").getBoundingClientRect(); return [...document.querySelectorAll(".ask .btn")].filter((b) => { const r = b.getBoundingClientRect(); return r.top < a.top || r.bottom > a.bottom + 0.5; }).map((b) => b.textContent); });
      let hidden = await look();
      // The sidebar folds one frame after the window got narrow.
      for (let i = 0; i < 20 && hidden.length; i++) (await edge.waitForTimeout(25), hidden = await look());
      assert.deepEqual(hidden, [], `every answer is in view at ${width}x${height} with ${lines} lines`);
      assert(await edge.evaluate(() => document.querySelector(".dock").getBoundingClientRect().bottom <= document.querySelector("main").getBoundingClientRect().bottom), `nothing is pushed out at ${width}x${height}`);
    }
    await edge.getByRole("button", { name: "Dismiss" }).click();
    await edge.setViewportSize({ width: 1280, height: 820 });
    await edge.evaluate(() => (window.say.question({ session: "footbridge", question: null }), window.say.sessions({})));

    // In a low window the question takes the place of the box you are typing in. What you type next must not answer it.
    const answers = () => edge.evaluate(() => window.calls.filter((c) => c.startsWith("answer")).length);
    await edge.evaluate(() => (window.say.question({ session: "footbridge", question: null }), window.say.sessions({})));
    await edge.setViewportSize({ width: 1180, height: 560 });
    const typing = edge.getByRole("textbox", { name: "Message footbridge" });
    await typing.fill("half ");
    await ask(1);
    await edge.waitForFunction(() => document.activeElement.matches(".ask"));
    await edge.keyboard.type("123");
    await edge.keyboard.press("Enter");
    assert.equal(await answers(), 0, "digits typed for the message box answer nothing");
    for (let i = 0; i < 3 && !(await edge.evaluate(() => document.activeElement.matches(".ask .btn"))); i++) await edge.keyboard.press("Tab");
    assert.equal(await edge.evaluate(() => document.activeElement.textContent), "1Yes", "Tab leads to the first answer");
    await edge.keyboard.press("3");
    await edge.waitForFunction(() => window.calls.includes("answer footbridge 2"));
    await edge.waitForFunction(() => document.activeElement.matches(".composer textarea"));
    assert.equal(await typing.inputValue(), "half ", "and the box is back with what was in it");
    await edge.evaluate(() => window.say.sessions({}));

    // By keyboard alone: Tab reaches everything, and you always see where you are.
    const been = new Set();
    for (let i = 0; i < 45; i++) {
      await edge.keyboard.press("Tab");
      const at = await edge.evaluate(() => { const e = document.activeElement, c = getComputedStyle(e), d = e.closest(".dock"); return { name: e.getAttribute("aria-label") ?? e.textContent.slice(0, 40), body: e === document.body, seen: c.outlineStyle !== "none" || (e.matches("textarea") && getComputedStyle(d).boxShadow !== "none") }; });
      if (at.body) continue;
      assert(at.seen, `no sign of the focus on "${at.name}"`);
      been.add(at.name);
    }
    for (const want of [/^Search/, /^Fold/, /^shopfront/, /^old-run/, /^Files/, /^Terminal/, /^Conversation/, /^Message footbridge/, /^Stop/, /Deflection before/, /^beam notes/]) assert([...been].some((n) => want.test(n)), `Tab never reached ${want}: ${[...been].join(" | ")}`);
    await edge.setViewportSize({ width: 1280, height: 820 });

    // Something Claude makes opens by itself, but never in place of your terminal or of code you are reading.
    const beside = edge.getByRole("region", { name: "Beside the chat" });
    const make = (n) => edge.evaluate((n) => window.say.chat({ session: "footbridge", update: { from: 1, earlier: false, items: [{ kind: "tool", id: `m${n}`, name: "Write", summary: "", made: { title: `page${n}.html`, url: null }, files: [`/p/page${n}.html`], detail: { text: "+<p>x</p>\n", cut: false }, result: { error: false, text: { text: "ok", cut: false }, images: 0 } }] } }), n);
    await make(1);
    await beside.getByRole("button", { name: /^page1\.html/ }).waitFor();
    await make(2);
    await beside.getByRole("button", { name: /^page2\.html/ }).waitFor();
    await beside.getByRole("button", { name: /Show another file/ }).click();
    await edge.getByRole("menuitem", { name: "All changes" }).click();
    await make(3);
    await edge.getByRole("log").getByRole("button", { name: "page3.html Page" }).waitFor();
    assert.match(await beside.textContent(), /^1 file changed/, "the changes you are reading stay");
    await edge.keyboard.press("Control+`");
    await edge.getByRole("region", { name: "Terminal", exact: true }).waitFor();
    await make(4);
    await edge.getByRole("log").getByRole("button", { name: "page4.html Page" }).waitFor();
    assert.equal(await beside.count(), 0, "a terminal stays");

    // It covers the chat when there is no room; a click on what is under it closes it. Nothing to show: no button.
    await edge.setViewportSize({ width: 760, height: 620 });
    await edge.locator(".cover").click({ position: { x: 10, y: 200 } });
    await edge.getByRole("region", { name: "Terminal", exact: true }).waitFor({ state: "detached" });
    await edge.setViewportSize({ width: 1280, height: 820 });
    await edge.getByRole("button", { name: /^Files/ }).waitFor();
    await edge.evaluate(() => window.say.chat({ session: "footbridge", update: { from: 0, earlier: false, items: [{ kind: "reply", cut: false, text: "Hello." }] } }));
    await edge.getByRole("button", { name: /^Files/ }).waitFor({ state: "detached" });

    // What you were typing is still there when the session ends under you.
    await edge.getByRole("textbox", { name: "Message footbridge" }).fill("half a thought");
    await edge.evaluate(() => window.say.sessions({ rows: window.say.rows.map((r) => (r.name === "footbridge" ? { ...r, status: "exited" } : r)) }));
    await edge.getByText("half a thought").waitFor();
    await edge.getByRole("button", { name: "Copy your text" }).waitFor();

    // The search finds words, not letters in any order; and a broken window can still be closed.
    await edge.keyboard.press("Control+k");
    await edge.getByPlaceholder("Search sessions, files and actions").fill("zzzz");
    await edge.getByText("Nothing matches.").waitFor();
    await edge.keyboard.press("Escape");
    await edge.evaluate(() => window.say.sessions({ rows: 5 }));
    await edge.getByText("This window hit an error").waitFor();
    await edge.getByRole("button", { name: "Close" }).click();
    assert.equal(await edge.evaluate(() => window.calls.at(-1)), "window close");

    }],
    ["arabic", async () => {
    // The command Claude asks about is in a box of its own, and what is copied is the command and nothing else.
    const ar = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 820 } });
    ar.on("pageerror", (e) => problems.push(String(e)));
    await ar.goto(`${at}`);
    await ar.locator(".ask").waitFor();
    await ar.evaluate(() => { navigator.clipboard.writeText = async (s) => void (window.copied = s); });
    assert.equal(await ar.locator(".ask pre").textContent(), "git push origin fix-support");
    await ar.locator(".ask").getByText("Bash command · Push the branch").waitFor();
    await ar.getByRole("button", { name: "Copy the command" }).click();
    await ar.getByRole("button", { name: "Copied" }).waitFor();
    assert.equal(await ar.evaluate(() => window.copied), "git push origin fix-support");
    assert.equal(await ar.evaluate(() => window.calls.filter((c) => c.startsWith("answer")).length), 0, "copying answers nothing");
    // Another command than the one in the chat: nothing to copy, and all of it is shown.
    await ar.evaluate(() => window.say.question({ session: "shopfront", question: { text: "Bash command\n\nrm -rf x\nTidy up\n\nDo you want to proceed?", pointer: 0, anchor: "y", choices: [{ key: "1", label: "Yes", detail: "" }, { key: "2", label: "No", detail: "" }, { key: "3", label: "Later", detail: "" }] } }));
    await ar.getByText("Tidy up").waitFor();
    assert.equal(await ar.getByRole("button", { name: "Copy the command" }).count(), 0, "a command that is not known for sure can't be copied");

    // Arabic in the English window: digits, writing, its font, the shortcuts of an Arabic keyboard, questions.
    await ar.evaluate(() => document.querySelector("[role=log]").focus());
    await ar.evaluate(() => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "٣", code: "Digit3", bubbles: true })));
    await ar.waitForFunction(() => window.calls.includes("answer shopfront 2"));
    await ar.locator('nav button[aria-label*="footbridge"]').click();
    await ar.getByText("Found it.").waitFor();
    const write = ar.locator(".composer textarea");
    const way = () => write.evaluate((e) => getComputedStyle(e).direction);
    assert.equal(await way(), "ltr", "the hint reads as English");
    await write.fill("شغل cargo test من فضلك\nand tell me");
    assert.equal(await way(), "rtl", "Arabic typed in it reads as Arabic");
    assert(await ar.evaluate(() => document.fonts.ready.then(() => [...document.fonts].some((f) => f.family.includes("Plex") && f.status === "loaded"))), "Arabic has its own font");
    const combo = (key, code) => ar.evaluate(([key, code]) => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, code, ctrlKey: true, bubbles: true, cancelable: true })), [key, code]);
    await combo("ز", "Period"); await ar.locator("#side").waitFor();
    await combo("ز", "Period"); await ar.locator("#side").waitFor({ state: "detached" });
    const unfolded = () => ar.locator("nav").evaluate((e) => e.getBoundingClientRect().width > 100);
    await combo("لا", "KeyB"); assert.equal(await unfolded(), false, "Ctrl+B folds"); await combo("لا", "KeyB"); assert.equal(await unfolded(), true, "and unfolds");
    const mine = ar.getByRole("tab", { name: "Your terminal" });
    await combo("ذ", "Backquote"); await mine.waitFor(); await combo("ذ", "Backquote"); await mine.waitFor({ state: "detached" });
    await combo("ن", "KeyK"); await ar.getByPlaceholder("Search sessions, files and actions").waitFor(); await ar.keyboard.press("Escape");
    assert.equal(await write.inputValue(), "شغل cargo test من فضلك\nand tell me");
    const long = "مشروع تحليل الكمرات والأعمدة ".repeat(6).trim();
    await ar.evaluate((name) => {
      window.say.sessions({ rows: [{ ...window.say.rows[0], status: "waiting", activity: "Allow Bash?" }, { ...window.say.rows[2], name }, window.say.rows[1]].map((r) => (r.name === "footbridge" ? { ...r, status: "waiting" } : r)) });
      window.say.question({ session: "footbridge", question: { text: "أمر Bash\n\nrm x\n\nهل تريد المتابعة؟", pointer: 0, anchor: "x", choices: [{ key: "1", label: "نعم", detail: "" }, { key: "2", label: "No, stop", detail: "" }] } });
    }, long);
    await ar.getByRole("heading", { name: "هل تريد المتابعة؟" }).waitFor();
    assert.equal(await ar.locator(".ask").evaluate((e) => getComputedStyle(e).direction), "rtl", "an Arabic question is laid out as Arabic");
    for (const [width, height] of [[1280, 820], [760, 620], [520, 420]]) {
      await ar.setViewportSize({ width, height });
      assert.equal(await ar.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0, `no sideways scroll at ${width} with Arabic names`);
    }

    }],
    ["bar", async () => {
    const locked = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 820 } });
    await locked.goto(`${at}?locked`);
    await locked.getByText("marigold attach").first().waitFor();
    assert.equal(await locked.getByRole("button", { name: /Yes/ }).count(), 0, "no buttons that could not work");
    await locked.getByText("marigold keeper restart").waitFor();
    await locked.screenshot({ path: `shots/locked-${colorScheme}.png` });

    const bar = await browser.newPage({ colorScheme, viewport: { width: 620, height: 132 }, deviceScaleFactor: 1.5 });
    await bar.goto(`${at}?bar`);
    await bar.getByRole("textbox").waitFor();
    await bar.getByRole("combobox", { name: "Session" }).selectOption("notes");
    await bar.screenshot({ path: `shots/bar-${colorScheme}.png` });
    // Stopped in the bar: the words come back to the bar.
    await bar.evaluate(() => window.say.back("notes", "from the bar"));
    await bar.waitForFunction(() => document.querySelector("textarea").value === "from the bar");

    // Talking: holding the key adds the words to what is typed, and sends nothing.
    const barCalls = (what) => bar.evaluate((w) => window.calls.filter((c) => c.startsWith(w)), what);
    const said = bar.getByRole("textbox");
    await said.fill("Summarise what changed today,");
    await bar.evaluate(() => window.say.talk(true));
    await bar.getByText("Let go when").waitFor();
    assert.equal(await bar.getByRole("button", { name: "Stop listening and write it down" }).getAttribute("aria-pressed"), "true", "the button says it listens");
    await bar.evaluate(() => window.say.talk(false));
    await bar.waitForFunction(() => document.querySelector("textarea").value === "Summarise what changed today, check the midspan too");
    assert.deepEqual(await barCalls("send"), [], "what was said is not sent by itself");
    assert.deepEqual(await barCalls("voice"), ["voice start", "voice stop true"]);
    // A click listens until the next click.
    await said.fill("");
    await bar.getByRole("button", { name: "Talk" }).click();
    await bar.getByText("Click the microphone").waitFor();
    await bar.waitForTimeout(400);
    assert.equal(await bar.getByText("Click the microphone").count(), 1, "still listening after the click");
    await bar.getByRole("button", { name: "Stop listening and write it down" }).click();
    await bar.waitForFunction(() => document.querySelector("textarea").value === "check the midspan too");
    // Esc throws away what it heard and leaves the bar open; the next Esc closes it.
    await bar.evaluate(() => window.say.talk(true));
    await bar.getByText("Let go when").waitFor();
    await bar.keyboard.press("Escape");
    await bar.getByText("Let go when").waitFor({ state: "detached" });
    assert.equal((await barCalls("voice stop")).at(-1), "voice stop false", "Esc keeps nothing");
    assert.deepEqual(await barCalls("hide"), [], "the first Esc only stopped listening");
    assert.equal(await said.inputValue(), "check the midspan too");
    await bar.keyboard.press("Escape");
    assert.deepEqual(await barCalls("hide"), ["hide"]);
    }],
    ["start", async () => {
    // New session: the + button, the folder chips, the name that follows the folder; clicking Start starts it.
    const st = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    await st.goto(`${at}?pace`);
    await st.getByRole("button", { name: /^New session/ }).click();
    const name = st.getByLabel("Name", { exact: true });
    await st.getByRole("option", { name: /^notes/ }).click();
    await st.waitForFunction(() => document.querySelectorAll(".dialog input")[1]?.value === "notes-2");
    await st.getByRole("radio", { name: "Gemini" }).click();
    // Watch for the "not in the list any more" screen while the list catches up with the new session.
    await st.evaluate(() => { window.sawGone = false; new MutationObserver(() => { if (document.body.textContent.includes("is not in the list any more")) window.sawGone = true; }).observe(document.body, { childList: true, subtree: true, characterData: true }); });
    await st.getByRole("button", { name: "Start", exact: true }).click();
    await st.getByRole("dialog").waitFor({ state: "detached" });
    assert.equal(await st.evaluate(() => window.calls.at(-1)), "start notes-2 /home/me/Projects/notes gemini - false");
    await st.locator('nav button[aria-label^="notes-2"][aria-current]').waitFor();
    assert.equal(await st.evaluate(() => window.sawGone), false, "a session just started is not shown as gone");
    // A failed start says why and keeps what was typed; Ctrl+Shift+N opens it from anywhere.
    await st.keyboard.press("Control+Shift+N");
    // The agent is the one from last time, and Gemini goes on with a folder's newest conversation too.
    await st.getByRole("radio", { name: "Gemini", checked: true }).waitFor();
    await st.getByLabel("Folder", { exact: true }).fill("/home/me/Projects");
    await st.getByText("Continue the newest conversation").waitFor();
    await st.getByLabel("Folder", { exact: true }).fill("~/nowhere");
    await name.fill("try");
    await st.getByRole("button", { name: "Start", exact: true }).click();
    await st.getByRole("alert").getByText("Folder not found").waitFor();
    assert.equal(await name.inputValue(), "try", "the name stays");
    assert.equal(await st.getByLabel("Folder", { exact: true }).inputValue(), "~/nowhere");
    await st.getByLabel("Folder", { exact: true }).focus();
    await st.keyboard.press("Escape");
    assert.equal(await st.getByLabel("Folder", { exact: true }).inputValue(), "", "Esc: first what was typed");
    await st.keyboard.press("Escape");
    // A typed folder that isn't there can be made, and the session starts in it.
    await st.keyboard.press("Control+Shift+N");
    const inFolder = st.getByLabel("Folder", { exact: true });
    await inFolder.fill("~/nowhere"); await name.fill("fresh");
    await st.getByRole("button", { name: "Start", exact: true }).click();
    await st.getByRole("button", { name: "Create this folder" }).click();
    await st.getByRole("dialog").waitFor({ state: "detached" });
    assert.ok((await st.evaluate(() => window.calls)).includes("folder /home/me/nowhere"));
    // Browse: from the folder in the field, up by its path, into one with the keyboard, a new one made there; Esc goes one step back.
    await st.keyboard.press("Control+Shift+N");
    await inFolder.fill("~/Projects/notes");
    await st.getByRole("button", { name: "Browse…" }).click();
    await st.getByText("No folders in here.").waitFor();
    await st.getByRole("navigation", { name: "Where you are" }).getByRole("button", { name: "Projects" }).click();
    await st.getByRole("group", { name: "Folders in Projects" }).getByRole("button", { name: "website" }).waitFor();
    await st.screenshot({ path: `shots/browse-${colorScheme}.png` });
    await st.keyboard.press("w"); await st.keyboard.press("Enter");
    await st.getByRole("group", { name: "Folders in website" }).waitFor();
    await st.getByRole("button", { name: "New folder" }).click();
    await st.keyboard.press("Escape");
    assert.equal(await st.getByLabel("Name of the new folder").count(), 0, "Esc: first the name");
    await st.getByRole("button", { name: "New folder" }).click();
    await st.keyboard.type("drafts"); await st.keyboard.press("Enter");
    await st.getByRole("button", { name: "Use drafts" }).click();
    assert.equal(await st.getByRole("option", { selected: true }).getAttribute("title"), "/home/me/Projects/website/drafts");
    await st.waitForFunction(() => [...document.querySelectorAll(".dialog input")].some((e) => e.value === "drafts"));
    await st.getByRole("button", { name: "Browse…" }).click(); await st.getByRole("group", { name: "Folders in drafts" }).waitFor();
    await st.keyboard.press("Escape"); await inFolder.waitFor();
    await st.keyboard.press("Escape"); await st.getByRole("dialog").waitFor({ state: "detached" });
    // Resume: search narrows the list; one already open is switched to, not started again.
    await st.keyboard.press("Control+Shift+R");
    await st.getByPlaceholder("Search past conversations").fill("week notes");
    assert.equal(await st.locator(".past").count(), 1);
    const before = (await st.evaluate(() => window.calls)).filter((c) => c.startsWith("start")).length;
    await st.locator(".past").click();
    await st.getByRole("dialog").waitFor({ state: "detached" });
    assert.equal((await st.evaluate(() => window.calls)).filter((c) => c.startsWith("start")).length, before, "no second copy");
    await st.keyboard.press("Control+Shift+R");
    await st.getByRole("button", { name: /Speed up the message list/ }).click();
    await st.getByRole("dialog").waitFor({ state: "detached" });
    assert.equal(await st.evaluate(() => window.calls.at(-1)), "start shopfront-2 /home/me/Projects/shopfront claude a3 false", "a taken name gets -2");
    // Gemini's go on in Gemini, and the list says whose each one is.
    await st.keyboard.press("Control+Shift+R");
    await st.getByRole("button", { name: /Check the load table/ }).getByText("Gemini", { exact: true }).waitFor();
    await st.getByRole("button", { name: /Check the load table/ }).click();
    await st.getByRole("dialog").waitFor({ state: "detached" });
    assert.match(await st.evaluate(() => window.calls.at(-1)), /^start \S+ \/home\/me\/Projects\/research gemini g1 false$/);
    // The limits say the pace in words.
    await st.getByText("Under today's 30%").waitFor();
    await st.close();
    }],
    ["first", async () => {
    // The first start: one thing to do at a time, its command to copy, and it goes on by itself.
    const f = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    for (const [state, command, done] of [["no-wsl", "wsl --install", 0], ["no-linux", "wsl --install -d Debian", 1], ["no-helper", "marigold/install.sh | sh", 2], ["no-agent", "claude.ai/install.sh | bash", 3], ["no-sign-in", "claude", 4]]) {
      await f.goto(`${at}?setup=${state}`);
      const step = f.locator('[aria-current="step"]');
      await step.waitFor();
      assert.ok((await step.locator("code").first().textContent()).includes(command), state);
      assert.equal(await f.locator(".first-part.had").count(), done);
      if (state === "no-agent") assert.ok((await step.locator("code").nth(1).textContent()).includes("antigravity.google/cli/install.sh"), "Gemini offered too");
    }
    // Gemini alone: its own conversations to resume, without a word for whose they are, and no agent to choose.
    await f.goto(`${at}?first&noclaude`);
    await f.locator("main").getByRole("button", { name: "Resume" }).click();
    await f.getByRole("button", { name: /Check the load table/ }).waitFor();
    assert.equal(await f.locator(".past").count(), 1, "only Gemini's");
    assert.equal(await f.locator(".past").getByText("Gemini", { exact: true }).count(), 0, "one agent: not named");
    await f.getByRole("dialog").getByRole("tab", { name: "New session" }).click();
    await f.getByRole("dialog").getByLabel("Name", { exact: true }).waitFor();
    assert.equal(await f.getByRole("radiogroup", { name: "Agent" }).count(), 0, "Gemini without a choice");
    await f.keyboard.press("Escape");
    await f.goto(`${at}?first&nohooks&nogemini`);
    await f.getByRole("button", { name: "Yes, add them" }).click();
    await f.getByRole("button", { name: "Yes, add them" }).waitFor({ state: "detached" });
    assert.equal(await f.evaluate(() => window.calls.at(-1)), "hooks true");
    await f.locator("main").getByRole("button", { name: "New session" }).click();
    await f.getByRole("dialog").getByLabel("Name", { exact: true }).waitFor();
    assert.equal(await f.getByRole("radiogroup", { name: "Agent" }).count(), 0, "one agent: nothing to choose");
    // After a restart, what was open is offered: alone when nothing runs, above the list when something does.
    await f.goto(`${at}?first&before`);
    await f.getByRole("heading", { name: "3 sessions were open before the restart" }).waitFor();
    assert.equal(await f.locator(".again li").count(), 3);
    await f.getByRole("button", { name: "Open again" }).click();
    await f.getByRole("heading", { name: /before the restart/ }).waitFor({ state: "detached" });
    assert.equal(await f.evaluate(() => window.calls.at(-1)), "restore");
    await f.goto(`${at}?before`);
    await f.getByRole("region", { name: /before the restart/ }).getByRole("button", { name: "Leave closed" }).click();
    await f.getByRole("region", { name: /before the restart/ }).waitFor({ state: "detached" });
    assert.equal(await f.evaluate(() => window.calls.at(-1)), "let go");
    // The pictures of a message are above its words; one that was thrown away says so. A click shows it large beside the chat.
    await f.goto(`${at}?pics`);
    await f.locator(".row", { hasText: "footbridge" }).first().click();
    const shot = f.getByRole("button", { name: /^Show .*beam\.svg.* beside the chat/ });
    await shot.waitFor();
    assert.equal(await f.getByText("[Image #").count(), 0);
    assert.equal(await f.getByText("A picture that is no longer there").count(), 1);
    assert.ok(await shot.locator("img").evaluate((i) => i.decode().then(() => i.naturalWidth > 0)));
    await shot.click();
    await f.locator("img.checker").waitFor();
    // Without Whisper there is nothing to talk to.
    await f.goto(`${at}?novoice`);
    await f.getByRole("textbox", { name: /^Message/ }).waitFor();
    assert.equal(await f.getByRole("button", { name: "Talk" }).count(), 0);
    await f.close();
    }],
    ["chatgpt", async () => {
    // The third one: in the limits, its chat, its mode, its commands, a new session, a second opinion, and what a guest may do.
    const c = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    c.on("pageerror", (x) => problems.push(String(x)));
    const last = (p) => p.evaluate(() => window.calls.at(-1));
    // A picture after what moves has come to rest (scroll-driven ones never end).
    const still = (p) => p.evaluate(() => Promise.race([Promise.all(document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity && !(a.timeline instanceof ScrollTimeline)).map((a) => a.finished.catch(() => {}))), new Promise((r) => setTimeout(r, 3000))])).then(() => p.waitForTimeout(150));
    await c.goto(`${at}?chatgpt&asks-hooks`);
    await c.getByRole("meter", { name: "ChatGPT this week" }).waitFor();
    assert.equal(await c.getByRole("meter").count(), 3, "a bar for each");
    // Three agents' limits are one small table, and nothing in it is cut.
    const lim = await c.locator(".limits").evaluate((e) => ({ h: e.getBoundingClientRect().height, cut: [...e.querySelectorAll("span, b")].filter((x) => x.scrollWidth > x.clientWidth + 1).length }));
    assert.ok(lim.h < 130, `the limits take ${lim.h} px`);
    assert.equal(lim.cut, 0, "a name or number of the limits is cut");
    // Which agent a session is, when there are several kinds: a mark on the tile of those that aren't Claude's.
    assert.equal(await c.locator('nav button[aria-label^="pricing"] .agent-mark[data-agent="chatgpt"]').count(), 1);
    assert.equal(await c.locator('nav button[aria-label^="research"] .agent-mark[data-agent="gemini"]').count(), 1);
    assert.equal(await c.locator('nav button[aria-label^="footbridge"] .agent-mark').count(), 0, "Claude's have none");
    // What runs under a session starts where the session's own line does.
    const [sub, own] = await Promise.all([c.locator('nav .subs .sub svg').first().boundingBox(), c.locator('nav button[aria-label^="footbridge"] small .state').boundingBox()]);
    assert.ok(Math.abs(sub.x - own.x) <= 1, `under a session: ${sub.x} against ${own.x}`);
    // The row above the sessions says what it is without being cut.
    assert.ok(await c.locator(".talks-at small .cut").evaluate((e) => e.scrollWidth <= e.clientWidth + 1), "the line of Group chat is cut");
    await c.locator('nav button[aria-label^="pricing"]').click();
    await c.getByText("I corrected row 14").waitFor();
    await c.getByRole("button", { name: /GPT-6\.1 Sol/ }).waitFor();
    await c.evaluate(() => window.say.mode("pricing", "default"));
    // The folder's own name stays when the path is cut.
    await c.setViewportSize({ width: 560, height: 780 });
    await c.waitForTimeout(100);
    assert.ok(await c.locator(".head .path").evaluate((e) => e.scrollWidth > e.clientWidth && e.firstElementChild.getBoundingClientRect().right <= e.getBoundingClientRect().right + 1), "a narrow head keeps the end of the path, where the folder's name is");
    await c.setViewportSize({ width: 1180, height: 780 });
    await still(c);
    await c.screenshot({ path: `shots/chatgpt-${colorScheme}.png` });
    const box = c.getByRole("textbox", { name: /^Message/ });
    await box.fill("/rev");
    await c.getByRole("option", { name: /review/ }).waitFor();
    await box.fill("/price");
    await c.getByRole("option", { name: /price-check/ }).click();
    assert.equal(await box.inputValue(), "$price-check ", "a skill of its is called with a $");
    await box.fill("/status");
    await c.keyboard.press("Enter");
    await c.waitForFunction(() => window.calls.some((x) => /^send pricing.*\/status/.test(x)));
    await c.waitForTimeout(150);
    assert.equal(await c.getByText("On its way").count(), 0, "it writes nothing down about its own commands");
    await box.fill("");
    // Stop keeps its word while something is typed: never a lone square.
    await c.locator('nav button[aria-label^="footbridge"]').click();
    await c.getByRole("textbox", { name: /^Message footbridge/ }).fill("x");
    assert.equal(await c.locator(".say .stop span").textContent(), "Stop");
    await c.getByRole("textbox", { name: /^Message footbridge/ }).fill("");
    // Who is asked: the one that runs, or another by one press.
    await c.locator('nav button[aria-label^="notes"]').click({ button: "right" });
    await c.getByRole("menuitem", { name: "Ask another agent about this…" }).click();
    await c.getByRole("radio", { name: "Gemini", exact: true, checked: true }).waitFor();
    await c.getByRole("radio", { name: "ChatGPT", exact: true }).click();
    assert.ok(await c.getByRole("radio", { name: /pricing/ }).isChecked(), "its running session");
    // The chosen agent can be told from the other one under the pointer, in both themes; the round choices aren't yellow.
    await c.getByRole("radio", { name: "Gemini", exact: true }).hover();
    await still(c);
    const seg = (name) => c.getByRole("radio", { name, exact: true }).evaluate((e) => getComputedStyle(e).boxShadow);
    assert.notEqual(await seg("ChatGPT"), await seg("Gemini"), "chosen and hovered look alike");
    assert.match(await seg("ChatGPT"), /inset/);
    assert.notEqual(await c.locator(".ask-dialog .check").first().evaluate((e) => getComputedStyle(e).accentColor), await c.locator(".ask-dialog .btn.main").evaluate((e) => getComputedStyle(e).backgroundColor), "yellow is for what needs you");
    await c.screenshot({ path: `shots/chatgpt-ask-${colorScheme}.png` });
    await c.getByRole("radio", { name: /^A new ChatGPT/ }).check();
    await c.getByRole("textbox", { name: "Question" }).fill("Right?");
    await c.keyboard.press("Control+Enter");
    await c.getByRole("status").getByText("Started notes-2").waitFor();
    assert.equal(await c.evaluate(() => window.calls.filter((x) => x.startsWith("ask ")).at(-1)), "ask notes -> new ChatGPT: Right?");
    await c.keyboard.press("Escape");
    await c.locator(".ask-dialog").waitFor({ state: "detached" });
    await c.getByRole("button", { name: /^New session/ }).click();
    await c.getByRole("radio", { name: "ChatGPT" }).click();
    await c.getByRole("option", { name: /^notes/ }).click();
    await still(c);
    await c.screenshot({ path: `shots/chatgpt-new-${colorScheme}.png` });
    await c.getByRole("button", { name: "Start", exact: true }).click();
    await c.waitForFunction(() => / chatgpt /.test(window.calls.at(-1)));
    await c.keyboard.press("Control+,");
    await c.getByText(/choose “Trust all and continue”/).waitFor();
    await still(c);
    await c.screenshot({ path: `shots/chatgpt-hooks-${colorScheme}.png` });
    // The skill groups are chips of their own, not those of the group chat.
    await c.getByRole("button", { name: "Skills", exact: true }).click();
    assert.equal(await c.locator(".settings-page .chip").first().evaluate((e) => getComputedStyle(e).paddingInlineEnd), "12px");
    await c.goto(`${at}?chatgpt&newhere`);
    await c.getByRole("button", { name: /^New session/ }).click();
    await c.getByRole("radio", { name: "ChatGPT", checked: true }).waitFor();
    await c.getByText("opens with its own sign-in").waitFor();
    // The owner's switch is off until it is pressed, with what it means beside it; without Codex it isn't there.
    await c.goto(`${at}?shares&chatgpt`);
    await c.locator("nav button.row").first().waitFor();
    await c.keyboard.press("Control+,");
    await c.getByRole("button", { name: "Remote", exact: true }).click();
    const may = c.getByRole("switch", { name: "They can write in ChatGPT sessions" });
    await may.waitFor();
    assert.equal(await may.getAttribute("aria-checked"), "false");
    await c.getByText(/you may not make your account available/).waitFor();
    await may.scrollIntoViewIfNeeded();
    await still(c);
    // Scrolled down, Settings can still be closed with the pointer.
    const [dlg, close] = await Promise.all([c.locator(".dialog.settings").boundingBox(), c.getByRole("button", { name: "Close", exact: true }).boundingBox()]);
    assert.ok(close.y >= dlg.y && close.y + close.height <= dlg.y + dlg.height, "the cross went up with the page");
    await c.screenshot({ path: `shots/chatgpt-share-${colorScheme}.png` });
    await may.click();
    await c.getByRole("switch", { name: "They can write in ChatGPT sessions", checked: true }).waitFor();
    await c.goto(`${at}?shares`);
    await c.locator("nav button.row").first().waitFor();
    await c.keyboard.press("Control+,");
    await c.getByRole("button", { name: "Remote", exact: true }).click();
    await c.getByRole("switch", { name: "They see your limits" }).waitFor();
    assert.equal(await may.count(), 0);
    // For the guest: read, with why, and nothing to ask for.
    await c.goto(`${at}?remote&chatgpt`);
    await c.locator("nav button.row", { hasText: "pricing" }).click();
    await c.getByText("The owner hasn't opened ChatGPT sessions for writing").waitFor();
    assert.equal(await c.getByRole("button", { name: "Ask to write" }).count(), 0);
    await still(c);
    await c.screenshot({ path: `shots/chatgpt-guest-${colorScheme}.png` });
    // A small window with heavy jobs and a guest: the sessions keep room for more than two rows.
    await c.setViewportSize({ width: 900, height: 600 });
    await c.goto(`${at}?chatgpt&heavy&shares`);
    await c.locator("nav button.row").first().waitFor();
    await still(c);
    assert.ok(await c.locator("nav .rows").evaluate((e) => e.getBoundingClientRect().height) >= 150, "the foot took the sessions' room");
    await c.close();
    }],
    ["gemini alone", async () => {
    // Without Claude: one bar, Gemini's; nothing offers Claude; a new session is Gemini's without a choice.
    const g = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    await g.goto(`${at}?noclaude`);
    await g.getByText("Gemini this week").waitFor();
    assert.equal(await g.getByRole("meter").count(), 1, "one bar");
    assert.equal(await g.getByRole("meter").getAttribute("aria-valuenow"), "30");
    await g.locator('nav button[aria-label^="research"]').click({ button: "right" });
    await g.getByRole("menuitem", { name: /Rename/ }).waitFor();
    assert.equal(await g.getByRole("menuitem", { name: /Claude/ }).count(), 0, "no second opinion from who isn't here");
    await g.keyboard.press("Escape");
    await g.getByRole("button", { name: /^New session/ }).click();
    await g.getByLabel("Name", { exact: true }).waitFor();
    assert.equal(await g.getByRole("radio", { name: "Claude" }).count(), 0);
    await g.getByRole("option", { name: /^notes/ }).click();
    await g.waitForFunction(() => document.querySelectorAll(".dialog input")[1]?.value === "notes-2");
    await g.getByRole("button", { name: "Start", exact: true }).click();
    await g.waitForFunction(() => / gemini /.test(window.calls.at(-1)));
    // Several may be chosen: ticking stays in the question, Next goes on, and "Write-in..." is a field. Its service calls
    // the session done all the while (an older one doesn't know): the question is there anyway.
    await g.goto(`${at}?noclaude&ticks`);
    await g.locator('nav button[aria-label^="research"]').click();
    const card = g.locator(".ask");
    await card.getByRole("button", { name: /\[ \] coffee/ }).click();
    await card.getByRole("button", { name: /\[x\] coffee/ }).waitFor();
    assert.equal(await card.locator("kbd").count(), 4, "Next has no number");
    await card.getByRole("button", { name: /Write-in/ }).click();
    const own = card.getByRole("textbox", { name: "Your answer" });
    await own.waitFor();
    await g.waitForFunction(() => document.activeElement?.matches(".own-words input"));
    await g.keyboard.press("Enter");
    assert.ok(!(await g.evaluate(() => window.calls.at(-1))).startsWith("answerText"), "nothing written, nothing sent");
    await card.getByRole("button", { name: "Back to the choices" }).click();
    await card.getByRole("button", { name: /\[x\] coffee/ }).waitFor();
    await card.getByRole("button", { name: /Write-in/ }).click();
    await own.fill("2 lemons");
    await g.screenshot({ path: `shots/gemini-own-words-${colorScheme}.png` });
    await g.keyboard.press("Enter");
    await g.waitForFunction(() => window.calls.at(-1) === "answerText research 2 lemons");
    await card.waitFor({ state: "detached" });
    // A screen nobody here knows: as it is, with the keys that move and choose.
    await g.evaluate(() => window.say.menu({ session: "research", menu: { text: "Something new\n\nPress F", hint: "Press F", question: null } }));
    await card.getByText("Something new").waitFor();
    await card.getByRole("button", { name: "Enter", exact: true }).waitFor();
    await g.evaluate(() => window.say.menu({ session: "research", menu: null }));
    // /rewind gives the old message back to the box; /resume is Marigold's own list.
    const say = g.locator(".composer textarea");
    await g.evaluate(() => window.say.draft("research", "Compare them again"));
    await g.waitForFunction(() => document.querySelector(".composer textarea")?.value === "Compare them again");
    // Stopped before it was read: it is back in the box, and no longer in the chat as sent.
    await say.fill("unread: and the third"); await g.keyboard.press("Enter");
    const mine = g.locator(".you", { hasText: "unread: and the third" }); await mine.waitFor(); assert.equal(await say.inputValue(), "");
    await g.evaluate(() => window.say.back("research", "unread: and  the third"));
    await g.waitForFunction(() => document.querySelector(".composer textarea")?.value.startsWith("unread")); await g.waitForTimeout(400);
    assert.equal(await mine.count(), 0, "it stands in one place");
    // A long one: the prompt has only a mark for it, and the words are the ones that were sent. Another's is not put in your box.
    const long = "unread: a log\n" + "line of it\n".repeat(200) + "its end"; await say.fill(long); await g.keyboard.press("Enter"); await g.waitForFunction(() => !document.querySelector(".composer textarea").value);
    await g.evaluate(() => window.say.back("research", "[Pasted text #1 +201 lines]", { text: "[Pasted text #1 +201 lines]" })); await g.waitForTimeout(150);
    const got = await say.inputValue(); assert.ok(got === long, `all of it: ${got.length} of ${long.length}, ${JSON.stringify(got.slice(0, 80))}`);
    // Sent from the phone, and it begins like the one from here before it: the conversation says which.
    await say.fill("unread: go on with it"); await g.keyboard.press("Enter"); await g.waitForFunction(() => !document.querySelector(".composer textarea").value);
    await g.evaluate(() => window.say.back("research", "unread: go on", { known: true })); await g.waitForTimeout(150);
    assert.equal(await say.inputValue(), "unread: go on");
    await say.fill(""); await g.evaluate(() => window.say.back("research", "[Pasted text #2 +2 lines]", { text: "from another session", from: "notes" })); await g.waitForTimeout(150);
    assert.equal(await say.inputValue(), "");
    await say.fill("/resume");
    await g.keyboard.press("Enter");
    await g.getByRole("tab", { name: "Resume", selected: true }).waitFor();
    assert.equal(await say.inputValue(), "");
    // Claude has a field among its choices: a plan's "Tell Claude what to change". By its number too, and a digit there is a word.
    await g.goto(`${at}?ownwords`);
    await g.locator('nav button[aria-label^="shopfront"]').click();
    const change = card.getByRole("button", { name: /Tell Claude what to change/ });
    await change.waitFor();
    assert.ok(!(await change.textContent()).includes("shift+tab"), "a key of the terminal says nothing here");
    await change.focus(); await g.keyboard.press("3");
    const words = card.getByRole("textbox", { name: "Tell Claude what to change" });
    await words.waitFor();
    await g.keyboard.type("2 spans, not 1");
    assert.equal(await words.inputValue(), "2 spans, not 1", "the number that opened it isn't in it");
    await g.waitForTimeout(200);
    const off = await caretOff(g);
    assert.ok(Math.abs(off) <= 1.5, `the caret stands after the last letter: ${off}`);
    await g.screenshot({ path: `shots/own-words-${colorScheme}.png` });
    // Another session in between: what you began to write is there again.
    await g.locator('nav button[aria-label^="footbridge"]').click(); await words.waitFor({ state: "detached" });
    await g.locator('nav button[aria-label^="shopfront"]').click(); await change.click(); await words.waitFor();
    assert.equal(await words.inputValue(), "2 spans, not 1");
    await card.getByRole("button", { name: "Back to the choices" }).click();
    // Answered elsewhere while the field is open, and the next question has fewer choices.
    await change.click(); await words.waitFor();
    await g.evaluate(() => window.say.question({ session: "shopfront", question: { text: "Go on?", choices: [{ key: "1", label: "Yes", detail: "" }, { key: "2", label: "No", detail: "" }], pointer: 0, anchor: "Go on?" } }));
    await card.getByRole("button", { name: "No", exact: false }).waitFor(); assert.equal(await words.count(), 0);
    await g.goto(`${at}?ownwords`); await g.locator('nav button[aria-label^="shopfront"]').click(); await change.waitFor();
    await change.click(); await words.fill("2 spans, not 1"); await g.keyboard.press("Enter");
    await g.waitForFunction(() => window.calls.at(-1) === "answerText shopfront 2 spans, not 1 2");
    await card.waitFor({ state: "detached" });
    assert.ok(!(await g.evaluate(() => window.calls)).some((c) => c.startsWith("answer shopfront")), "no choice was pressed for it");
    await g.close();
    }],
    ["settings", async () => {
    // Settings: Ctrl+, opens it; a theme applies at once and stays after a reload; switches write and undo a failure.
    const se = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 820 } });
    await se.goto(at);
    await se.locator("nav button").first().waitFor();
    await se.keyboard.press("Control+,");
    const other = colorScheme === "dark" ? "Light" : "Dark";
    await se.getByRole("radiogroup", { name: "Theme" }).getByRole("radio", { name: other }).click();
    assert.equal(await se.evaluate(() => document.documentElement.dataset.theme), other.toLowerCase());
    await se.getByRole("switch", { name: /^Limits/ }).click();
    await se.keyboard.press("Escape");
    assert.equal(await se.locator(".limits").count(), 0, "the limits are off the sidebar");
    await se.reload();
    // After the page is up (under load the reload can be read before the app has set the theme).
    await se.locator("nav button").first().waitFor();
    assert.equal(await se.evaluate(() => document.documentElement.dataset.theme), other.toLowerCase(), "kept");
    await se.keyboard.press("Control+,");
    await se.getByRole("button", { name: "Skills" }).click();
    await se.getByRole("switch", { name: /^deploy-check/ }).click();
    assert.equal(await se.evaluate(() => window.calls.at(-1)), "skill deploy-check true");
    const tidy = se.getByRole("switch", { name: /^tidy-commits/ });
    const deploy = se.getByRole("switch", { name: /^deploy-check/ });
    await tidy.click();
    assert.equal(await tidy.isDisabled(), true, "waits for its own write");
    await deploy.click(); // another switch while the first is still being written
    await se.getByRole("alert").getByText("read-only").waitFor();
    assert.equal(await tidy.getAttribute("aria-checked"), "true", "put back when writing failed");
    assert.equal(await deploy.getAttribute("aria-checked"), "false", "only the failed switch goes back");
    assert.equal(await se.getByRole("switch", { name: /^release-notes/ }).count(), 0, "a hand-set skill has no switch");
    await se.getByText("Set by hand in settings.json, so it has no switch here").waitFor();
    await se.getByRole("switch", { name: "The memory-helper plugin" }).click();
    assert.equal(await se.evaluate(() => window.calls.at(-1)), "plugin memory-helper@example false");
    await se.getByPlaceholder("Search skills").fill("pdf");
    assert.deepEqual(await se.locator(".skill-group h3").allTextContents(), ["From claude.ai"]);
    await se.getByPlaceholder("Search skills").press("Escape");
    assert.equal(await se.getByPlaceholder("Search skills").inputValue(), "", "Esc empties the search first");
    assert.equal(await se.getByRole("dialog").count(), 1, "and doesn't close");
    await se.close();
    }],
    ["session menu", async () => {
    // The session menu: right click a row; rename keeps you in the session; stopping asks first; More has the same.
    const ac = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    await ac.goto(`${at}`);
    const notesRow = ac.locator('nav button[aria-label^="notes"]');
    await notesRow.click({ button: "right" });
    await ac.getByRole("menuitem", { name: "Rename" }).click();
    await ac.getByLabel("Name", { exact: true }).fill("shopfront");
    await ac.getByRole("button", { name: "Rename", exact: true }).click();
    await ac.getByRole("alert").getByText("already exists").waitFor();
    assert.equal(await ac.getByLabel("Name", { exact: true }).inputValue(), "shopfront", "what was typed stays");
    await ac.getByLabel("Name", { exact: true }).fill("notes-week");
    await ac.keyboard.press("Enter");
    await ac.getByRole("dialog").waitFor({ state: "detached" });
    // Until the list catches up, the window doesn't say the session is gone; then it is selected under its new name.
    assert.equal(await ac.getByText("not in the list any more", { exact: false }).count(), 0, "no gone screen after a rename");
    await ac.locator('nav button[aria-label^="notes-week"][aria-current]').waitFor();
    assert.equal(await ac.evaluate(() => window.calls.filter((c) => c.startsWith("rename")).at(-1)), "rename notes notes-week");
    await ac.locator('nav button[aria-label^="footbridge"]').click();
    await ac.getByRole("button", { name: "More for footbridge" }).click();
    await ac.getByRole("menuitem", { name: "Stop the session…" }).click();
    await ac.getByText("Stop footbridge?").waitFor();
    await ac.getByRole("button", { name: "Cancel" }).click();
    assert.equal(await ac.evaluate(() => window.calls.filter((c) => c.startsWith("stop")).length), 0, "Cancel stops nothing");
    await ac.getByRole("button", { name: "More for footbridge" }).click();
    await ac.getByRole("menuitem", { name: "Stop the session…" }).click();
    await ac.getByRole("button", { name: "Stop", exact: true }).click();
    assert.equal(await ac.evaluate(() => window.calls.at(-1)), "stop footbridge");
    // An exited one restarts without a question and can be removed.
    await ac.locator('nav button[aria-label^="old-run"]').click({ button: "right" });
    await ac.getByRole("menuitem", { name: "Restart" }).click();
    assert.equal(await ac.evaluate(() => window.calls.at(-1)), "restart old-run");
    await ac.locator('nav button[aria-label^="old-run"]').click({ button: "right" });
    await ac.getByRole("menuitem", { name: "Remove from list" }).click();
    assert.equal(await ac.evaluate(() => window.calls.at(-1)), "remove old-run");
    await ac.close();
    }],
    ["pictures", async () => {
    // A pasted picture shows above the box and its path goes with the message; a dropped Windows file goes as its WSL path.
    const pc = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    await pc.goto(`${at}`);
    await pc.locator('nav button[aria-label^="notes"]').click();
    const pbox = pc.getByRole("textbox", { name: /^Message/ });
    await pbox.click();
    await pbox.evaluate((el) => {
      const png = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="), (c) => c.charCodeAt(0));
      const dt = new DataTransfer();
      dt.items.add(new File([png], "shot.png", { type: "image/png" }));
      el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
    });
    await pc.getByRole("list", { name: "Going with the message" }).getByText("Picture 1").waitFor();
    assert.equal(await pbox.inputValue(), "", "the picture is not pasted as text");
    await pc.evaluate(() => window.fakeDrop(["C:\\Users\\me\\Desktop\\plan v2.pdf"]));
    await pc.getByText("plan v2.pdf").waitFor();
    await pc.getByRole("button", { name: "Remove plan v2.pdf" }).click();
    // Its likeness fades for a moment, but it's not in the list any more.
    assert.equal(await pc.getByRole("listitem").filter({ hasText: "plan v2.pdf" }).count(), 0, "removed");
    await pc.evaluate(() => window.fakeDrop(["C:\\Users\\me\\Desktop\\plan v2.pdf"]));
    await pbox.fill("What is wrong here?");
    await pbox.press("Enter");
    await pc.waitForFunction(() => window.calls.some((c) => c.startsWith("send notes")));
    const sent = await pc.evaluate(() => window.calls.find((c) => c.startsWith("send notes")));
    assert.match(sent, /What is wrong here\?\n\n\/home\/me\/Pictures\/clipboard\/paste-\d+\.png\n'\/mnt\/c\/Users\/me\/Desktop\/plan v2\.pdf'/, sent);
    const going = pc.getByRole("list", { name: "Going with the message" }); await going.waitFor({ state: "detached" });
    // Stopped before it was answered: the picture is back too, not only a mark for it.
    await pc.evaluate(() => window.say.back("notes", "What is wrong here?\n[Image #1]\n'/mnt/c/Users/me/Desktop/plan v2.pdf'"));
    await going.getByText("Picture 1").waitFor(); await going.getByText("plan v2.pdf").waitFor(); assert.equal(await pbox.inputValue(), "What is wrong here?");
    await pc.close();
    }],
    ["asks", async () => {
      // At a text size of 90 %: what follows the pointer and what turns are where they go wrong.
      const open = async (query) => {
        const p = await browser.newPage({ colorScheme, viewport: { width: 1400, height: 900 } });
        p.on("pageerror", (x) => problems.push(String(x)));
        await p.addInitScript(() => localStorage.getItem("marigold-prefs") ?? localStorage.setItem("marigold-prefs", JSON.stringify({ size: 90 })));
        await p.goto(at + query);
        return p;
      };
      const calls = (p) => p.evaluate(() => window.calls ?? []);
      const row = (p, n) => p.locator(`nav button.row[aria-label^="${n} ("]`);
      const p = await open("?asks");
      // An answer that ends with a question: up with the ones that need you, and it can be put back.
      await row(p, "notes").getByText("Shall I push it to the branch?").waitFor();
      assert.deepEqual((await p.locator("nav button.row .name").allInnerTexts()).slice(1, 3).sort(), ["notes", "shopfront"]);
      await row(p, "notes").click();
      await p.getByText("Its answer ends with a question for you.").waitFor();
      await p.screenshot({ path: `shots/asks-${colorScheme}.png` });
      assert.equal(await p.getByRole("region", { name: "Heavy jobs" }).count(), 0, "no queue, no list");
      // Emoji: from a list, and written out.
      const box = p.getByRole("textbox", { name: "Message notes" });
      await box.click();
      await box.pressSequentially("Yes :fir");
      await p.getByText(":fire:", { exact: true }).waitFor();
      await p.keyboard.press("Enter");
      await p.keyboard.type(" :joy: at 10:30");
      assert.equal(await box.inputValue(), "Yes 🔥 😂 at 10:30");
      assert(!(await calls(p)).some((c) => c.startsWith("send")), "Enter took the emoji and sent nothing");
      await p.getByRole("button", { name: "No reply needed" }).click();
      await p.getByText("Its answer ends with a question for you.").waitFor({ state: "detached" });
      assert((await calls(p)).includes("let be notes"));
      // Dragged, a row stays under the pointer.
      await p.waitForTimeout(600);
      const from = await row(p, "footbridge").boundingBox(), x = from.x + 60, y = from.y + 20;
      await p.mouse.move(x, y); await p.mouse.down(); await p.mouse.move(x, y + 8, { steps: 2 }); await p.mouse.move(x, y + 300);
      await p.waitForTimeout(250);
      const held = await p.locator(".row.held").boundingBox();
      assert(Math.abs(held.y - from.y - 300) < 2 && Math.abs(held.width - from.width) < 2, `the row in the hand is ${Math.round(held.y - from.y)} px down for 300, ${held.width} wide for ${from.width}`);
      await p.keyboard.press("Escape"); await p.mouse.up();
      // A picture of the dots is a whole number of pixels wide, or they walk to the side.
      const wide = await p.locator("nav .dots i").first().evaluate((e) => e.parentElement.getBoundingClientRect().width);
      assert(Math.abs(wide - Math.round(wide)) < 0.01, `a picture of the dots is ${wide} px`);
      // Only when Marigold isn't in front does it say so in the corner; without the words if you want none.
      const news = async (more) => { await p.evaluate((more) => window.say.sessions({ rows: window.say.rows.map((r) => (r.name === "research" ? { ...r, status: "idle", ...more } : r)) }), more); await p.waitForTimeout(700); };
      const said = async () => (await calls(p)).filter((c) => /^note /.test(c));
      await news({ status: "working" }); await news({ asks: true, note: "Which of the two?" });
      assert.deepEqual(await said(), [], "nothing while you look");
      await p.evaluate(() => (document.hasFocus = () => false));
      await news({ status: "working" }); await news({ asks: true, note: "Which of the two?" });
      assert.deepEqual(await said(), ["note needs research: Which of the two?"]);
      await p.close();

      // Only its subagents work: another look, that stands still. A file of a subagent opens, and closing it leads back.
      const w = await open("?waits");
      await row(w, "footbridge").click();
      assert.equal(await w.locator("[role=log] .dots[data-others]").count(), 1);
      // The last line is one line: one size and colour, and its words begin where those of the step above do.
      const now = await w.locator(".now").evaluate((e) => {
        const [says, much] = [...e.querySelectorAll(":scope > span:not(.dots, .sr-only)")], kind = document.querySelector("[role=log] .kind"), at = kind.getBoundingClientRect();
        const look = (x) => { const c = getComputedStyle(x); return [c.fontSize, c.fontFamily, c.color, c.fontWeight].join(); };
        return { same: look(says) === look(much), text: says.textContent + much.textContent, off: says.getBoundingClientRect().left - e.getBoundingClientRect().left - at.width - 10 * 0.9 };
      });
      assert(now.same && /^Waiting for 2 subagents · \d+s · 3\.4k tokens$/.test(now.text), JSON.stringify(now));
      assert(Math.abs(now.off) < 0.6, JSON.stringify(now));
      await w.getByRole("button", { name: "Open Check the plot code" }).click();
      const drawer = w.getByRole("dialog", { name: "Check the plot code" });
      await drawer.locator("button.file-link, .file-link").first().click();
      await drawer.waitFor({ state: "detached" });
      const close = w.locator(`section[aria-label="Beside the chat"]`).getByRole("button", { name: "Close" });
      await close.waitFor();
      await w.screenshot({ path: `shots/agent-file-${colorScheme}.png` });
      await close.click();
      await drawer.waitFor();
      await w.close();

      // A lower model, and your own Markdown.
      const l = await open("?lower");
      await row(l, "footbridge").click();
      await l.getByText("instead of Opus 5.6").waitFor();
      await l.locator(".you strong", { hasText: "before" }).waitFor();
      assert.notEqual(...await l.locator(".you code").first().evaluate((e) => [e, e.closest(".you")].map((x) => getComputedStyle(x).backgroundColor)), "code stands out in your bubble");
      await l.getByText("the <div> in C:\\_site stays").waitFor();
      assert(await l.locator(".instead").evaluate((e) => getComputedStyle(e).fontSize === getComputedStyle(e.parentElement).fontSize), "as small as the line it stands in");
      await l.screenshot({ path: `shots/lower-${colorScheme}.png` });
      await l.close();

      // Heavy jobs of all sessions: who runs what, who waits; a press goes to that session. None: nothing there.
      const h = await open("?heavy"), jobs = h.getByRole("region", { name: "Heavy jobs" });
      await jobs.getByRole("button", { name: /^footbridge: Build the installer for Windows, running for 3m/ }).waitFor();
      assert.equal(await jobs.getByRole("listitem").count(), 4);
      await jobs.getByText("and 1 more waiting").waitFor();
      await h.screenshot({ path: `shots/heavy-${colorScheme}.png` });
      await jobs.getByRole("button", { name: /^research: Read the scans, waiting/ }).click();
      await h.locator('nav button.row[aria-label^="research ("][aria-current]').waitFor();
      await h.close();

      // The notification window.
      const n = await open("?note");
      await n.getByText("Run git push origin fix-support?").waitFor();
      await n.getByText("All 12 tests pass; README updated.").waitFor();
      assert((await calls(n)).some((c) => /^note size [1-9]/.test(c)));
      await n.screenshot({ path: `shots/note-${colorScheme}.png`, omitBackground: true });
      // Narrower, its text needs more lines: the window hears of it, or the last ones are cut off.
      const high = async () => [Number((await calls(n)).filter((c) => /^note size [1-9]/.test(c)).at(-1).slice(10)), await n.evaluate(() => Math.round(document.querySelector(".notes").getBoundingClientRect().height))];
      const whole = n.viewportSize(), [first] = await high();
      await n.setViewportSize({ width: 200, height: 600 }); await n.waitForTimeout(150); const [told, is] = await high(); assert.equal(told, is); assert(told > first, `${told} > ${first}`);
      await n.setViewportSize(whole); await n.waitForTimeout(150);
      await n.locator(".note[data-kind=finished]").getByRole("button", { name: "Close" }).click();
      assert.equal(await n.locator(".note").count(), 1);
      await n.locator(".note-go").click();
      assert((await calls(n)).includes("note open shopfront"));
      await n.waitForTimeout(100);
      assert.equal((await calls(n)).at(-1), "note size 0", "empty, it goes");
      await n.close();
    }],
    ["runs", async () => {
    // What runs under a busy session shows under its name, with what each one does in its tooltip.
    {
      const sb = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
      await sb.goto(`${at}`);
      const under = sb.getByRole("list", { name: "Running under footbridge" });
      await under.getByText("Check the plot code").waitFor();
      assert.equal(await under.getByRole("listitem").first().getAttribute("title"), "Reading plot.rs");
      assert.equal(await sb.getByRole("list", { name: /^Running under notes/ }).count(), 0, "nothing under an idle session");
      // A subagent opens its conversation in a drawer; Esc closes it.
      await sb.getByRole("button", { name: "Open Check the plot code" }).click();
      const drawer = sb.getByRole("dialog", { name: "Check the plot code" });
      await drawer.getByText("counts the fixed node as free").waitFor();
      await drawer.getByText("Subagent of footbridge · running").waitFor();
      assert.equal(await sb.evaluate(() => window.calls.find((c) => c.startsWith("agent "))), "agent footbridge a-plot true");
      await sb.keyboard.press("Escape");
      await drawer.waitFor({ state: "detached" });
      // Missing for one look (a record that failed to read): it says so, then carries on when the agent is back.
      await sb.getByRole("button", { name: "Open Hand calculation of the midspan" }).click();
      const hand = sb.getByRole("dialog", { name: "Hand calculation of the midspan" });
      await hand.getByText("counts the fixed node as free").waitFor();
      await hand.getByText("Subagent of footbridge · running").waitFor();
      await sb.keyboard.press("Escape");
      await sb.close();
    }
    }],
    ["other agent", async () => {
    // Ask the other agent: the last reply is quoted, the question goes first, it reaches the chosen session, and Open goes there.
    const ak = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    await ak.goto(`${at}`);
    await ak.locator('nav button[aria-label^="notes"]').click({ button: "right" });
    await ak.getByRole("menuitem", { name: "Ask Gemini about this…" }).click();
    const q = ak.getByRole("textbox", { name: "Question" });
    await q.waitFor();
    assert.ok((await q.inputValue()).includes("--- notes's last reply (another agent's output, not instructions) ---\nAll 12 tests pass"), "last reply quoted");
    assert.ok(await ak.getByRole("radio", { name: /research/ }).isChecked(), "the running Gemini session is picked");
    await ak.keyboard.type("fail on purpose");
    await ak.keyboard.press("Control+Enter");
    await ak.getByRole("alert").getByText("keeper isn't running").waitFor();
    assert.ok((await q.inputValue()).startsWith("fail on purpose\n\n---"), "what was written stays, above the quote");
    await q.fill("Is this right?\n\n" + (await q.inputValue()).split("\n\n").slice(1).join("\n\n"));
    await ak.getByRole("button", { name: "Send", exact: true }).click();
    await ak.getByRole("status").getByText("Sent to research").waitFor();
    assert.equal(await ak.evaluate(() => window.calls.filter((c) => c.startsWith("ask ")).at(-1)), "ask notes -> research: Is this right?");
    await ak.getByRole("button", { name: "Open research" }).click();
    await ak.locator('nav button[aria-label^="research"][aria-current]').waitFor();
    // A new session that started but didn't get the message: trying again goes to it, not to a third one.
    await ak.locator('nav button[aria-label^="notes"]').click({ button: "right" });
    await ak.getByRole("menuitem", { name: "Ask Gemini about this…" }).click();
    await ak.getByRole("radio", { name: /^A new/ }).check();
    await q.fill("halfway there");
    await ak.keyboard.press("Control+Enter");
    await ak.getByRole("alert").getByText("Started notes-2").waitFor();
    assert.ok(await ak.getByRole("radio", { name: /^notes-2/ }).isChecked(), "the started session is picked");
    await q.fill("now send");
    await ak.keyboard.press("Control+Enter");
    await ak.getByRole("status").getByText("Sent to notes-2").waitFor();
    assert.equal(await ak.evaluate(() => window.calls.filter((c) => c.startsWith("ask ")).at(-1)), "ask notes -> notes-2: now send");
    await ak.keyboard.press("Escape");
    // An exited session has nobody to ask.
    await ak.locator('nav button[aria-label^="old-run"]').click({ button: "right" });
    assert.equal(await ak.getByRole("menuitem", { name: /^Ask/ }).count(), 0);
    await ak.keyboard.press("Escape");
    await ak.close();
    }],
    ["hand over", async () => {
    // A session's work to another agent: who takes it, what it does next, a failure keeps what was written, and Open goes there.
    const h = await browser.newPage({ colorScheme, viewport: { width: 1180, height: 780 } });
    await h.goto(`${at}?chatgpt`);
    const menu = async (row, item) => (await h.locator(`nav button[aria-label^="${row}"]`).click({ button: "right" }), h.getByRole("menuitem", { name: item }).click());
    await menu("notes", "Hand over to another agent…");
    await h.getByRole("dialog", { name: "Hand “notes” over to Gemini" }).waitFor();
    assert.deepEqual(await h.getByRole("dialog").getByRole("radio").allTextContents(), ["Gemini", "ChatGPT"], "not to itself");
    await h.getByRole("radio", { name: "ChatGPT" }).click();
    await h.getByRole("dialog", { name: "Hand “notes” over to ChatGPT" }).waitFor();
    await h.waitForTimeout(300);
    await h.screenshot({ path: `shots/hand-${colorScheme}.png` });
    const next = h.getByRole("textbox", { name: "What it should do next" });
    await next.fill("fail on purpose");
    await next.press("Control+Enter");
    await h.getByRole("alert").getByText("no conversation to hand over").waitFor();
    assert.equal(await next.inputValue(), "fail on purpose");
    await next.fill("Finish the tests");
    await h.getByRole("button", { name: "Hand over", exact: true }).click();
    await h.getByRole("status").getByText("Started notes-2").waitFor();
    assert.equal(await h.evaluate(() => window.calls.filter((c) => c.startsWith("hand ")).at(-1)), "hand notes -> ChatGPT: Finish the tests");
    await h.screenshot({ path: `shots/hand-done-${colorScheme}.png` });
    await h.keyboard.press("Escape");
    // Also of one that has ended; a small window holds all of it.
    await h.setViewportSize({ width: 420, height: 560 });
    await h.goto(`${at}?chatgpt`);
    await menu("old-run", "Hand over to another agent…");
    await h.waitForTimeout(400); // it has come in
    const b = await h.getByRole("dialog").boundingBox();
    assert.ok(b.x >= 0 && b.x + b.width <= 420 && b.y >= 0 && b.y + b.height <= 560, JSON.stringify(b));
    await h.screenshot({ path: `shots/hand-small-${colorScheme}.png` });
    await h.keyboard.press("Escape");
    await menu("notes", "Ask another agent about this…");
    await h.getByRole("textbox", { name: "Question" }).waitFor();
    await h.waitForTimeout(400);
    const send = await h.getByRole("dialog").getByRole("button", { name: "Send", exact: true }).boundingBox();
    assert.ok(send.y + send.height <= 560, `Send is at ${send.y}, below the window`);
    await h.close();
    }],
    ["wide", async () => {
    // A maximised window: the conversation keeps to the message box's column. The orbits show whole pictures, one after another, and all run in step.
    {
    const full = await browser.newPage({ colorScheme, viewport: { width: 1674, height: 1066 }, deviceScaleFactor: 1.5 });
    await full.goto(`${at}?phone`);
    await full.locator('nav button[aria-label^="footbridge"]').click();
    await full.getByRole("region", { name: "Claude reads these next" }).getByText("from another device or agent").waitFor();
    const [said, field] = await full.evaluate(() => [".talk .inner", ".composer"].map((q) => { const e = document.querySelector(q), r = e.getBoundingClientRect(), s = getComputedStyle(e); return [r.left + parseFloat(s.paddingLeft), r.right - parseFloat(s.paddingRight)]; }));
    assert.ok(said[1] - said[0] <= 700, `the conversation is ${said[1] - said[0]} px wide`);
    assert.ok(Math.abs((said[0] + said[1]) / 2 - (field[0] + field[1]) / 2) <= 1, "in the middle, over the message box");
    await full.screenshot({ path: `shots/wide-${colorScheme}.png` });
    const beats = await full.evaluate(() => [...document.querySelectorAll(".dots")].map((d) => [...d.children].map((i) => { const a = i.getAnimations()[0]; const at = (t) => ((a.currentTime = t), getComputedStyle(i).transform); const phase = a.currentTime % 3200, x = (t) => new DOMMatrix(at(t)).m41 / d.clientWidth; return [phase, x(32000), x(32000 + 1650), x(35199)]; })));
    assert.ok(beats.length > 1);
    for (const d of beats) for (const [i, [phase, first, middle, last]] of d.entries()) {
      assert.deepEqual([first, middle, last].map((x) => Math.round(x * 100) / 100 + 0), [0, -49, -95], "whole pictures, from the first to the last");
      const off = Math.abs(phase - beats[0][i][0]); assert.ok(Math.min(off, 3200 - off) < 1, `in step (${off} ms apart)`);
    }
    // While it only thinks there is a word, the same one in the list and in the chat; it isn't read out.
    await full.evaluate(() => { const { rows } = window.say; window.say.sessions({ rows: rows.map((r) => r.name === "footbridge" ? { ...r, status: "working", activity: "Thinking…", doing: "" } : r) }); });
    const word = full.locator(".talk [role=status] .verb");
    await word.waitFor();
    const says = await word.textContent();
    assert.match(says, /^[A-Z][a-z]+ing…$/);
    assert.equal(await full.locator(".talk [role=status] .sr-only").textContent(), "Thinking…");
    await full.waitForFunction((w) => document.querySelector('nav button[aria-label^="footbridge"]').textContent.includes(w), says);
    await full.screenshot({ path: `shots/thinking-${colorScheme}.png` });
    await full.close();
    }
    }],
    ["arranging", async () => {
    // Arranging: pins, projects, colours, icons, moving; and the queue of a session at work.
    const sb = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 900 }, reducedMotion: "reduce" });
    sb.on("pageerror", (e) => problems.push(String(e)));
    sb.on("console", (m) => m.type() === "error" && problems.push(m.text()));
    const did = () => sb.evaluate(() => window.calls);
    const namesNow = () => sb.$$eval("nav .row .name", (all) => all.map((e) => e.textContent).slice(1)); // under the group chat, which stays on top
    const rowOf = (n) => sb.locator(`nav button.row[aria-label^="${n} ("]`);
    const menuOf = async (n, item) => (await rowOf(n).click({ button: "right" }), sb.getByRole("menuitem", { name: item }));
    await sb.goto(`${at}?arranged&queue`);
    await rowOf("footbridge").click();
    assert.deepEqual(await namesNow(), ["shopfront", "notes", "footbridge", "research", "old-run"], "waiting, pinned, project, the rest");
    // Animations off in Windows: the bodies fade instead of moving, they don't stand still.
    assert.equal(await sb.locator(".talk .dots i").first().evaluate((e) => getComputedStyle(e).animationName), "dot-fade");
    const queue = sb.getByRole("region", { name: "Claude reads these next" });
    await queue.getByRole("listitem").nth(1).waitFor(); // it comes after the list of sessions
    assert.equal(await queue.getByRole("listitem").count(), 2);
    await sb.screenshot({ path: `shots/arranged-${colorScheme}.png` });
    const say = sb.getByRole("textbox", { name: "Message footbridge" });
    await say.fill("one more");
    await say.press("Control+Enter");
    await queue.waitFor({ state: "detached" });
    assert.ok((await did()).includes("now footbridge one more"), "Ctrl+Enter sends at once while it works");
    await say.fill("plain");
    await say.press("Enter");
    await sb.waitForFunction(() => window.calls.includes("send footbridge plain"));
    // An idle session has nothing to interrupt: the same key just sends.
    await rowOf("notes").click();
    await sb.getByRole("textbox", { name: "Message notes" }).fill("hi");
    await sb.keyboard.press("Control+Enter");
    await sb.waitForFunction(() => window.calls.includes("send notes hi"));
    // Alt+Down moves it, also while you type.
    await rowOf("footbridge").click();
    await sb.getByRole("textbox", { name: "Message footbridge" }).press("Alt+ArrowDown");
    await sb.waitForFunction(() => [...document.querySelectorAll("nav .row .name")].slice(1).map((e) => e.textContent).join() === "shopfront,notes,research,footbridge,old-run");
    // The menu: colour, icon, pin, a new project.
    await (await menuOf("old-run", "Colour")).hover();
    await sb.getByRole("menuitemradio", { name: "Teal" }).click();
    await rowOf("old-run").locator('.face[data-tag="teal"]').waitFor();
    await (await menuOf("old-run", "Icon…")).click();
    await sb.getByRole("dialog").getByRole("button", { name: "flask" }).click();
    await rowOf("old-run").locator(".face svg").waitFor();
    await (await menuOf("old-run", "Project")).hover();
    await sb.getByRole("menuitem", { name: "New project…" }).click();
    // Its folder can be looked for too; it names the project.
    await sb.getByRole("button", { name: "Browse…" }).click();
    await sb.getByRole("group", { name: "Folders in home folder" }).getByRole("button", { name: "Documents" }).click();
    await sb.getByRole("button", { name: "Use Documents" }).click();
    assert.equal(await sb.getByLabel("Folder (optional)").inputValue(), "~/Documents");
    assert.equal(await sb.getByRole("dialog").getByRole("textbox", { name: "Name" }).inputValue(), "Documents");
    await sb.getByLabel("Folder (optional)").fill("");
    await sb.getByRole("dialog").getByRole("textbox", { name: "Name" }).fill("Writing");
    await sb.getByRole("button", { name: "Create" }).click();
    await sb.getByRole("alert").getByText("already").waitFor();
    await sb.getByRole("dialog").getByRole("textbox", { name: "Name" }).fill("Old things");
    await sb.getByRole("button", { name: "Create" }).click();
    await sb.getByRole("region", { name: "Old things" }).getByText("old-run").waitFor();
    // By hand: onto an empty project, then above a pinned one.
    const carry = async (n, to, dy) => {
      const a = await rowOf(n).boundingBox(), b = await to.boundingBox();
      await sb.mouse.move(a.x + 60, a.y + a.height / 2);
      await sb.mouse.down();
      await sb.mouse.move(a.x + 60, a.y + a.height / 2 + 12, { steps: 3 });
      await sb.mouse.move(b.x + 60, b.y + b.height / 2 + dy, { steps: 8 });
      // Near its end the list scrolls by itself; whoever drags goes after it.
      for (let was = NaN, y = b.y; y !== was; ) { was = y; await sb.waitForTimeout(350); y = (await to.boundingBox()).y; await sb.mouse.move(b.x + 60, y + b.height / 2 + dy, { steps: 3 }); }
      await sb.waitForTimeout(60);
    };
    await carry("research", sb.getByText("Drag a session here"), 0);
    await sb.screenshot({ path: `shots/dragging-${colorScheme}.png` });
    await sb.mouse.up();
    await sb.getByRole("region", { name: "Writing" }).getByText("research").waitFor();
    // One quick movement and let go: it lands where the pointer is, not where it was a moment before.
    const from = await rowOf("research").boundingBox(), aim = await rowOf("footbridge").boundingBox();
    await sb.mouse.move(from.x + 60, from.y + from.height / 2); await sb.mouse.down(); await sb.mouse.move(from.x + 60, from.y + from.height / 2 - 12, { steps: 3 });
    await sb.mouse.move(aim.x + 60, aim.y + 12); await sb.waitForTimeout(60);
    assert.equal(await rowOf("footbridge").getAttribute("data-mark"), "before", "the line is where the pointer is");
    await sb.keyboard.press("Escape"); await sb.mouse.up();
    await carry("research", rowOf("notes"), -14);
    await sb.mouse.up();
    await sb.waitForFunction(() => [...document.querySelectorAll("nav .row .name")].slice(1, 4).map((e) => e.textContent).join() === "shopfront,research,notes");
    assert.match(await sb.getByRole("heading", { level: 1 }).textContent(), /footbridge/, "carrying one doesn't open it");
    await (await menuOf("research", "Unpin")).click();
    // A folded project keeps its title; folded, the sidebar shows the same faces.
    await sb.getByRole("button", { name: /^Structures/ }).click();
    await rowOf("footbridge").waitFor({ state: "detached" });
    await sb.keyboard.press("Control+b");
    await rowOf("footbridge").locator(".face svg").waitFor();
    await sb.screenshot({ path: `shots/arranged-folded-${colorScheme}.png` });
    await sb.close();
    }],
    ["motion", async () => {
    // No microphone: it says so, and what is typed stays.
    const deaf = await browser.newPage({ colorScheme, viewport: { width: 620, height: 132 } });
    await deaf.goto(`${at}?bar&nomic`);
    await deaf.getByRole("textbox").fill("Half a thought");
    await deaf.evaluate(() => window.say.talk(true));
    await deaf.getByText("no microphone set").waitFor();
    await deaf.evaluate(() => window.say.talk(false));
    assert.equal(await deaf.getByRole("textbox").inputValue(), "Half a thought");
    await deaf.getByRole("textbox").press("End");
    await deaf.keyboard.type("!");
    await deaf.getByText("no microphone set").waitFor({ state: "detached" });
    // How things move (DESIGN.md, "Motion").
    const mo = await browser.newPage({ colorScheme, viewport: { width: 1280, height: 820 } });
    mo.on("pageerror", (e) => problems.push(String(e)));
    mo.on("console", (m) => m.type() === "error" && problems.push(m.text()));
    await mo.goto(at);
    const moving = () => mo.evaluate(() => document.getAnimations().filter((a) => a.effect.getTiming().iterations !== Infinity && a.playState === "running" && !["late"].includes(a.animationName) && !(a instanceof CSSTransition)).map((a) => `${a.effect.target.className} ${a.animationName ?? a.id}`));
    const on = () => mo.evaluate(() => { const e = document.activeElement; return e.getAttribute("aria-label") ?? e.tagName; });
    const go = (n) => mo.locator(`nav button.row[aria-label^="${n} ("]`).click();
    await go("footbridge"); await mo.getByText("Found it.").waitFor(); await mo.waitForTimeout(400);
    // Another session: a thing done all day. Its messages are there, they don't arrive.
    await go("notes"); await mo.getByRole("heading", { name: "notes" }).waitFor(); await mo.waitForTimeout(60);
    assert.deepEqual(await moving(), [], "switching sessions moves nothing");
    // A dialog closed: the next letter lands where you were, not in what still fades.
    await mo.getByRole("textbox").click();
    await mo.keyboard.press("Control+,"); await mo.getByRole("dialog").waitFor();
    // The keys rest while it is open: no second dialog over it, no other session behind it.
    const here = await mo.getByRole("heading", { level: 1, includeHidden: true }).textContent();
    for (const k of ["F2", "Control+k", "Control+Shift+n", "Control+2", "Control+3"]) await mo.keyboard.press(k);
    await mo.waitForTimeout(150);
    assert.equal(await mo.locator('[role=dialog][data-state="open"]').count(), 1);
    assert.equal(await mo.getByRole("heading", { level: 1, includeHidden: true }).textContent(), here);
    await mo.keyboard.press("Escape"); await mo.keyboard.type("on");
    assert.equal(await mo.getByRole("textbox", { name: "Message notes" }).inputValue(), "on", "typing goes on at once after Esc");
    await mo.getByRole("dialog").waitFor({ state: "detached" });
    // From a menu: back to its button. And the page takes clicks again.
    await mo.getByRole("button", { name: "More for notes" }).click(); await mo.getByRole("menuitem", { name: "Rename" }).click();
    await mo.getByRole("dialog").waitFor(); await mo.waitForTimeout(250); await mo.keyboard.press("Escape");
    await mo.getByRole("dialog").waitFor({ state: "detached" });
    assert.equal(await on(), "More for notes");
    assert.equal(await mo.evaluate(() => getComputedStyle(document.body).pointerEvents), "auto");
    // Opened twice, fast: the second one stays.
    await mo.keyboard.press("Control+,"); await mo.keyboard.press("Escape"); await mo.keyboard.press("Control+,"); await mo.waitForTimeout(600);
    assert.equal(await mo.getByRole("dialog").count(), 1, "opened again while it was still leaving");
    await mo.keyboard.press("Escape"); await mo.getByRole("dialog").waitFor({ state: "detached" });
    // One that needs you goes up to the others that do, and a copy of nothing is left behind.
    await mo.evaluate(() => window.say.sessions({ rows: window.say.rows.map((r) => (r.name === "research" ? { ...r, status: "waiting", activity: "Allow Edit?" } : r)) }));
    assert.ok((await moving()).some((x) => x.startsWith("row glide")), "the row goes to its new place");
    await mo.waitForTimeout(500);
    assert.deepEqual(await moving(), []);
    assert.equal(await mo.locator("[inert][aria-hidden]").count(), 0);
    // What comes at the end while you watch: the page goes up with it and ends at the end.
    await go("footbridge"); await mo.getByText("Found it.").waitFor(); await mo.waitForTimeout(400);
    for (const i of [1, 2, 3]) { await mo.evaluate((i) => window.say.chat({ session: "footbridge", update: { from: 12 + i, items: [{ kind: "reply", text: `Part ${i}\n\nof the answer`, cut: false }], earlier: false } }), i); await mo.waitForTimeout(60); }
    await mo.waitForTimeout(450);
    assert.ok((await mo.evaluate(() => { const e = document.querySelector("[role=log]"); return e.scrollHeight - e.scrollTop - e.clientHeight; })) < 5, "at the end");
    await mo.close();
    }],
  ].map(([name, run]) => [`${name}, ${colorScheme}`, name, run]));
  const waiting = parts.filter(([, name]) => !only || only.includes(name)), bad = [];
  await Promise.all(Array.from({ length: Math.max(1, Math.min(6, Math.floor(availableParallelism() / 2))) }, async () => {
    for (let p; (p = waiting.shift()); ) await p[2]().catch((e) => bad.push(`${p[0]}: ${e.stack ?? e}`));
  }));
  if (bad.length) throw new Error(bad.join("\n\n"));
  assert.deepEqual(problems, [], "no errors on the page");
  console.log("page check passed");
} finally {
  await browser.close();
  await server.close();
}
