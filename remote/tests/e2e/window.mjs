// Works both windows through their debugging ports, as two people would (window.py starts them).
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

await o.until("its four sessions", `["proj", "readonly", "hidden", "free"].every((n) => [...document.querySelectorAll("nav button.row .name")].some((b) => b.innerText === n))`);
await o.key(",", "Comma", 188, { modifiers: 2 }); await o.press("Remote");
const sharing = `document.querySelector("[role=switch][aria-label='Share my sessions']")`;
await o.until("the switch", `!!${sharing}`); await o.no("on from the start", `${sharing}.ariaChecked === "true"`); await o.press("the switch", sharing);
const invite = await o.until("the invitation", `[...document.querySelectorAll(".settings-page code")].map((c) => c.innerText).find((t) => t.startsWith("marigold-"))`); ok("owner: on, and an invitation");
await o.give("proj", "Not shared", "Can approve too"); await o.until("given", `!!${find("proj: Can approve too")}`); await o.give("readonly", "Not shared", "Can read"); await o.until("given", `!!${find("readonly: Can read")}`);
await o.give("free", "Not shared", "Can write"); await o.until("the warning", has("free doesn't ask you before it runs things")); await o.shot("1-owner-warning"); await o.press("Cancel"); await o.no("given without a yes", `!${find("free: Not shared")}`); ok("owner: gives, and is warned about one that doesn't ask");

await g.until("the setting up", has("Somebody shares with you?")); await g.press("Somebody shares with you?"); await g.until("the invitation's box", `!!document.querySelector("[aria-label=Invitation]")`); await g.no("sharing without a Linux", `!!${sharing}`);
await g.type("[aria-label=Invitation]", invite); await g.press("Connect"); const words = await g.until("the words", `document.querySelector(".four")?.innerText`, 40); await g.shot("2-guest-words"); ok("guest, without WSL: asks to come in");
await o.until("the same words", `document.querySelector(".sure .four")?.innerText === ${J(words)}`); await o.type(".sure .field", "Sam"); await o.shot("3-owner-words"); await o.press("Let them in"); ok("the same four words; let in");
await g.until("the shared sessions", `!!${row("proj")} && !!${row("readonly")}`); await g.no("the others", `!!${row("hidden")} || !!${row("free")}`); ok("guest: two sessions, no trace of the others");
await o.close(); await o.press("proj", row("proj"));

await g.press("proj", row("proj")); await g.until("the chat", has("hello from the owner")); await o.until("who is where", has("Sam is in proj")); ok("owner sees where they are");
let t = Date.now(); await g.say("good morning"); await g.until("on its way", has("good morning"), 2); await g.until("the answer", has("got it")); ok(`a message there and the answer back, ${((Date.now() - t) / 1000).toFixed(1)} s`);
await g.no("the message stands there twice", `[...document.querySelectorAll(".you")].filter((x) => x.innerText.includes("good morning")).length !== 1`);
await o.until("their message, with their name", has("Sam, your guest")); await o.no("the note is shown", has("who is not the owner"));
await g.say("ask run"); await g.until("the permission", `document.querySelectorAll(".ask .choices button").length === 2`); await g.until("what it runs", `document.querySelector(".ask").innerText.includes("rm notes.txt")`); await g.shot("4-guest-asks"); await g.press("Yes", `document.querySelector(".ask .choices button")`);
await g.until("the answer arrived", has("run got key 1")); await g.until("the question is gone", `!document.querySelector(".ask")`); ok("a permission: yes, once");
await g.js(`(async () => { const c = document.createElement("canvas"); c.width = 2400; c.height = 1200; const g = c.getContext("2d"); g.fillStyle = "#963"; g.fillRect(0, 0, 2400, 1200); const b = await new Promise((r) => c.toBlob(r)); const d = new DataTransfer(); d.items.add(new File([b], "a.png", { type: "image/png" })); document.querySelector(".composer textarea").dispatchEvent(new ClipboardEvent("paste", { clipboardData: d, bubbles: true, cancelable: true })); })()`);
await g.until("the picture in the box", `!!document.querySelector(".composer img")`); await g.say("what is this"); await g.until("the picture is said", has("(with a picture)")); await g.no("where it lies is shown", has("/pictures/")); await g.shot("5-guest-chat");
await o.until("the owner sees the picture", `[...document.querySelectorAll("[role=log] img")].some((i) => i.naturalWidth === 1600)`); await o.shot("6-owner-chat"); ok("a picture, seen on both sides");
await g.say("open plan"); await g.until("a plan is offered", has("A plan waits for an answer")); await g.press("Open"); const url = await g.until("its address", `document.querySelector("[title^='http://page.marigold.localhost']")?.title`); await g.shot("5b-guest-plan");
const edge = spawn("C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", ["--headless", "--remote-debugging-port=9335", `--user-data-dir=${process.cwd()}\\edge`, "--no-first-run", url], { stdio: "ignore" });
const e = await open("edge", 9335, "page.marigold.localhost"); await e.until("the plan in Edge", has("Build the span"), 40); await e.shot("5c-plan-in-edge"); await e.close_(); edge.kill();
const port = Number(new URL(url).port), H = { Host: `page.marigold.localhost:${port}`, "Content-Type": "application/json" };
const { request } = await import("node:http"); const ask = (method, path, body) => new Promise((r) => { const q = request({ host: "127.0.0.1", port, method, path, headers: H }, (a) => { let s = ""; a.on("data", (d) => (s += d)); a.on("end", () => r([a.statusCode, s])); }); q.on("error", (x) => fail(`${method} ${path}: ${x}`)); q.end(body); });
const plan = JSON.parse((await ask("GET", "/api/plan"))[1]); await ask("POST", "/api/deny", J({ feedback: "make it longer", serverSession: plan.serverSession }));
await g.until("the answer reached the session", has("make it longer")); await g.until("no page any more", `!${has("A plan waits for an answer")}`); ok("a plan, opened in Edge there and sent back");
await g.press("readonly", row("readonly")); await g.until("reads only", has("You can read this session.")); await g.no("can write", `!!document.querySelector(".composer textarea")`); ok("read only: no box");
await g.press("proj", row("proj")); await g.until("the chat again", has("good morning"));

await g.press("My own sessions"); await g.until("their own window", `!${has("Shared with you")}`); await o.until("the guest is gone", `${has("Sharing is on")} && !${has("Sam is ")}`, 10); ok("guest goes back to their own: not here any more");
await g.key(",", "Comma", 188, { modifiers: 2 }); await g.press("Remote"); await g.press("Open their sessions"); await g.until("in again without words", `!!${row("proj")}`, 40); await g.press("proj", row("proj")); await g.until("the chat", has("good morning")); await o.until("here again", has("Sam is in proj")); ok("and comes back without words");
await o.key(",", "Comma", 188, { modifiers: 2 }); await o.press("Remote"); await o.give("proj", "Can approve too", "Always private"); await g.until("private: gone", `!${row("proj")}`); await g.until("said", has("isn't shared any more")); await g.shot("7-guest-gone"); ok("made private: gone at once"); await o.shot("8-owner-settings");
await o.give("proj", "Always private", "Can write"); await g.until("back", `!!${row("proj")}`); ok("and back from private"); await o.close();
await o.press("Cut off"); await g.until("says that the line broke", has("The line broke."), 5); await o.until("nothing is shared", `!document.querySelector(".here")`); ok("cut off: said at once");
await o.key(",", "Comma", 188, { modifiers: 2 }); await o.press("Remote"); await o.press("the switch", sharing); await g.until("back by itself", `!${has("The line broke.")}`, 40); await g.say("still there?"); await g.until("works", has("still there?")); ok("on again: back by itself, and it works");
await o.press("the switch", sharing); await o.until("off", `${sharing}.ariaChecked === "false"`); ok("off");
// Nothing is shared and nobody looks after the private ones: one starts again and gets another name.
const call = (c, a) => `window.__TAURI_INTERNALS__.invoke(${J(c)}, ${J(a)}).then((r) => r ?? true)`;
if (!(await o.js(call("remote_ctl", { what: { do: "private", name: "readonly", on: true } })))) fail("owner: private");
if (!(await o.js(call("restart_session", { name: "readonly", plan: false })))) fail("owner: starts again");
await sleep(2500); if ((await o.js(call("rename_session", { name: "readonly", to: "taxes" }))) !== "taxes") fail("owner: another name");
const all = await o.js(call("remote_ctl", { what: { do: "full", hours: 2 } })), taxes = all?.sessions?.find((s) => s.name === "taxes");
if (!taxes?.private) fail(`owner: private under its new name ${J(all?.private)} ${J(taxes)}`); await o.js(call("remote_ctl", { what: { do: "off" } })); ok("a private session stays private when the window gives it another name");
console.log("done"); process.exit(0);
