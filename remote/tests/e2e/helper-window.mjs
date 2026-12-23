// Works both windows through their debugging ports, as two people would (helper-window.py starts them): the guest's computer runs a job of the owner's.
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)), t0 = Date.now(), J = JSON.stringify;
const ok = (m) => console.log(`ok ${((Date.now() - t0) / 1000).toFixed(1)} ${m}`);
const fail = (m) => { console.log("FAILED " + m); process.exit(1); };
const has = (t) => `document.body.innerText.includes(${J(t)})`;
const find = (t) => `[...document.querySelectorAll("button, [role=menuitemradio]")].findLast((b) => (b.getAttribute("aria-label") ?? b.innerText).trim().startsWith(${J(t)}) && !b.disabled)`;
const row = (n) => `[...document.querySelectorAll("nav button.row")].find((b) => b.querySelector(".name")?.innerText === ${J(n)})`;

async function open(who, port, at = "tauri.localhost") {
  let page;
  for (let i = 0; i < 100 && !page; i++) { await sleep(200); page = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).then((l) => l.find((p) => p.type === "page" && p.url.includes(at) && !p.url.includes("?bar")), () => null); }
  if (!page) fail(`no window: ${who}`);
  const ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
  let id = 0; const wait = new Map(); ws.onmessage = (e) => { const m = JSON.parse(e.data); wait.get(m.id)?.(m); wait.delete(m.id); };
  const cdp = (method, params = {}) => new Promise((r) => (wait.set(++id, r), ws.send(J({ id, method, params }))));
  const w = {
    js: async (e) => { const r = await cdp("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); return r.result?.exceptionDetails ? undefined : r.result?.result?.value; },
    shot: async (n) => writeFileSync(`${n}.png`, Buffer.from((await cdp("Page.captureScreenshot")).result.data, "base64")),
    until: async (what, e, s = 20) => { for (let i = 0; i < s * 10; i++) { const v = await w.js(e); if (v) return v; await sleep(100); } await w.shot(`failed-${who}`); fail(`${who}: ${what}\n${await w.js("document.body.innerText.slice(0, 1800)")}`); },
    // With the mouse, where it is: a menu doesn't open on a click() of a script.
    press: async (t, e = find(t)) => {
      await w.until(`the button ${t}`, `!!${e}`); await w.js(`${e}.scrollIntoView({ block: "center" })`); await sleep(150);
      const [x, y] = await w.js(`(() => { const b = ${e}.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
      for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
      await sleep(150);
    },
    type: async (sel, text) => { await w.js(`document.querySelector(${J(sel)}).focus()`); await cdp("Input.insertText", { text }); },
    key: async (key, code, windowsVirtualKeyCode, more = {}) => { for (const type of ["keyDown", "keyUp"]) await cdp("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode, ...more, ...(type === "keyDown" && key === "Enter" ? { text: "\r" } : {}) }); },
    close: async () => { await w.key("Escape", "Escape", 27); await w.until("the settings are closed", `!document.querySelector("[role=dialog]")`); },
    say: async (text) => { await w.type(".composer textarea", text); await w.key("Enter", "Enter", 13); },
    no: async (what, e) => { if (await w.js(e)) { await w.shot(`failed-${who}`); fail(`${who}: ${what}`); } },
    give: async (n, now, level) => { await w.press(`${n}: ${now}`); await w.press(level); },
  };
  w.close_ = () => cdp("Browser.close");
  if (who !== "edge") await w.until("the page", `!!document.querySelector("nav")`);
  return w;
}
const [o, g] = await Promise.all([open("owner", 9333), open("guest", 9334)]);
// What the session types in Linux is typed by helper-window.py: a line "run: …" from here, a line back when it has ended.
let back = ""; const waits = []; process.stdin.on("data", (d) => { back += d; let i; while ((i = back.indexOf("\n")) >= 0) { waits.shift()?.(JSON.parse(back.slice(0, i))); back = back.slice(i + 1); } });
const run = (...a) => { const p = new Promise((r) => waits.push(r)); console.log("run: " + J(a)); return p; };
const wide = async (w, n) => { if (await w.js("document.documentElement.scrollWidth > innerWidth")) fail(`${n}: something sticks out`); await w.shot(n); };

await o.until("its session", `!!${row("proj")}`); await o.key(",", "Comma", 188, { modifiers: 2 }); await o.press("Remote"); const sharing = `document.querySelector("[role=switch][aria-label='Share my sessions']")`; await o.press("the switch", sharing);
const invite = await o.until("the invitation", `[...document.querySelectorAll(".settings-page code")].map((c) => c.innerText).find((t) => t.startsWith("marigold-"))`); await o.give("proj", "Not shared", "Can write");
await g.key(",", "Comma", 188, { modifiers: 2 }); await g.press("Remote"); await g.until("its own page", `!!${sharing}`); await g.until("the invitation's box", `!!document.querySelector("[aria-label=Invitation]")`); await g.type("[aria-label=Invitation]", invite); await g.press("Connect"); await g.until("the words", `!!document.querySelector(".four")`, 40);
await o.until("who knocks", `!!document.querySelector(".sure .four")`); await o.type(".sure .field", "Sam"); await o.press("Let them in"); await g.until("the session", `!!${row("proj")}`); ok("connected");
await o.until("it says that it is off", has("Doesn't help now. Sam switches it on")); let r = await run("--", "true"); if (r.code !== 75) fail(J(r)); ok("nothing runs before a yes: " + r.err.split("\n")[0]);
const has2 = `document.querySelector(${J(`[role=switch][aria-label="Sam's computer may have proj"]`)})`; await o.press("the project", has2); await o.until("what goes", has("Copy proj to Sam's computer?")); await o.press("What stays here", `[...document.querySelectorAll("summary")].find((s) => s.innerText.startsWith("What stays here (1)"))`); await o.until("the secret in it", has(".env")); await wide(o, "10-owner-files"); await o.press("Allow"); await o.until("on", `${has2}?.ariaChecked === "true"`); ok("owner: sees the files, and allows the project");
await g.press("This computer doesn't help"); await g.until("the page", has("Help with heavy work")); if (!(await g.js(`[...document.querySelectorAll("[role=radio]")].find((b) => b.innerText === "8 hours").disabled`))) fail("on without the test");
for (const [what, words] of [["old", "is missing or older than this window"], ["bare", "sudo apt install bubblewrap"]]) { console.log("guest's Linux: " + what); await sleep(300); await g.press("Test it"); await g.until("what to do", has(words)); await wide(g, `11-guest-${what}`); ok(`guest, ${what === "old" ? "an older Marigold in Linux" : "no bubblewrap"}: ` + (await g.js(`document.querySelector("main [role=alert]").innerText`))); }
console.log("guest's Linux: whole"); await sleep(300); await g.press("Test it"); await g.until("the test", has("It held:"), 40); await wide(g, "11-guest-tested"); ok("guest: " + (await g.js(`document.querySelector(".sure b").innerText`))); await g.press("8 hours"); await g.until("on", has("This computer helps")); await o.until("the owner sees it", has("Helps now, with")); ok("on for tonight, and the owner sees it");
r = await run("--", "true"); if (r.code !== 75 || !r.err.includes("haven't said yes")) fail(J(r)); await g.until("asked", has("A session wants to run something of proj here")); await wide(g, "12-guest-asked"); await g.press("Allow"); await g.until("allowed", has("Projects you said yes to")); await sleep(1500); ok("guest: asked, and says yes");
r = await run("--get", "out.txt", "--", "sh", "-c", "cat a.txt; ls -A /mnt 2>&1; uname -s; echo built > out.txt; exit 4"); if (r.code !== 4 || !r.out.startsWith("one\n") || !r.out.includes("Linux") || !r.err.includes("1 file from Sam's computer")) fail(J(r)); ok("a job runs in the guest's Linux, through wsl.exe: output, code and result come back");
let p = run("--", "sh", "-c", "echo still going; sleep 7101"); await g.until("what runs", has("still going")); await wide(g, "13-guest-runs"); await g.press("Stop"); r = await p; if (r.code !== 75 || !r.err.includes("they stopped it")) fail(J(r)); r = await run("alive", "sleep 7101"); if (r.code !== 0) fail("still there"); ok("Stop in the window ends it, in Linux too");
await sleep(1000); await o.close(); await o.press("proj", row("proj")); await o.press("Run on Sam's computer"); await o.until("the words in the box", `document.querySelector(".composer textarea").value.startsWith("Run this on Sam's computer")`); await wide(o, "14-owner-button"); ok("owner: the button writes the request");
p = run("--", "sh", "-c", "echo still going; setsid sleep 7102 & sleep 7102"); await g.until("what runs", has("still going")); console.log("kill the guest"); r = await p; if (r.code !== 75) fail(J(r)); r = await run("alive", "sleep 7102"); if (r.code !== 0) fail("still there after the window died"); ok("the guest's window is killed: nothing goes on in Linux");
console.log("done"); process.exit(0);
