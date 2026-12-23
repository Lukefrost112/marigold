// Works the real window through its debugging port, as a person would (window.py starts it).
import { writeFileSync } from "node:fs";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)), t0 = Date.now();
const fail = (m) => { console.log("FAILED " + m); process.exit(1); };
const ok = (m) => console.log(`ok ${((Date.now() - t0) / 1000).toFixed(1)} ${m}`);
let page;
for (let i = 0; i < 100 && !page; i++) { await sleep(200); page = await fetch("http://127.0.0.1:9333/json").then((r) => r.json()).then((l) => l.find((p) => p.type === "page" && p.url.includes("tauri.localhost") && !p.url.includes("?bar")), () => null); }
if (!page) fail("no window");
if (process.env.TELL) console.log(JSON.stringify((await (await fetch("http://127.0.0.1:9333/json")).json()).map((p) => [p.type, p.url, p.title])));
const ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let id = 0; const wait = new Map(); ws.onmessage = (e) => { const m = JSON.parse(e.data); if (/exceptionThrown|consoleAPICalled/.test(m.method) && process.env.TELL) console.log(JSON.stringify(m.params).slice(0, 600)); wait.get(m.id)?.(m); wait.delete(m.id); };
const cdp = (method, params = {}) => new Promise((r) => (wait.set(++id, r), ws.send(JSON.stringify({ id, method, params }))));
const js = async (e) => { const r = await cdp("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); return r.result?.exceptionDetails ? undefined : r.result?.result?.value; };
const until = async (what, e, s = 25) => { for (let i = 0; i < s * 5; i++) { const v = await js(e); if (v) return v; await sleep(200); } await shot("failed"); fail(`${what}\n${await js("document.body.innerText.slice(0, 1500)")}`); };
const shot = async (n) => writeFileSync(`${n}.png`, Buffer.from((await cdp("Page.captureScreenshot")).result.data, "base64"));
const has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`;
const button = (t) => `[...document.querySelectorAll("button")].find((b) => (b.getAttribute("aria-label") ?? b.innerText).trim().startsWith(${JSON.stringify(t)}) && !b.disabled)`;
const press = async (t) => { await until(`the button ${t}`, `!!${button(t)}`); await js(`${button(t)}.click()`); };
const row = (n) => `[...document.querySelectorAll("nav button.row")].find((b) => b.querySelector(".name").innerText === ${JSON.stringify(n)})`;
const type = async (sel, text) => { await js(`document.querySelector(${JSON.stringify(sel)}).focus()`); await cdp("Input.insertText", { text }); };
const enter = async () => { for (const type of ["keyDown", "keyUp"]) await cdp("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: type === "keyDown" ? "\r" : undefined }); };
const say = async (text) => { await type(".composer textarea", text); await enter(); };

await cdp("Runtime.enable"); await until("the page", `!!document.querySelector("nav")`, 12); await js(`document.documentElement.style.zoom = "0.9"`);
await until("the settings", `(window.dispatchEvent(new KeyboardEvent("keydown", { key: ",", code: "Comma", ctrlKey: true, bubbles: true })), !!document.querySelector(".settings-tab"))`);
await press("Remote"); await until("the owner's page", `!!document.querySelector("[role=switch][aria-label='Share my sessions']")`); await shot("1-settings");
if (await js(`document.querySelector("[role=switch][aria-label='Share my sessions']").ariaChecked`) !== "false") fail("sharing is on for real"); ok("Settings, Remote: off, read from Linux");
await type("[aria-label=Invitation]", process.env.INVITE); await press("Connect");
const words = await until("the words", `document.querySelector(".four")?.innerText`, 40); await shot("2-words"); console.log("words " + words);
await until("the shared sessions", `!!${row("proj")} && !!${row("readonly")}`); if (await js(`!!${row("hidden")}`)) fail("hidden is shown"); ok("two sessions, the third isn't there");
await js(`${row("proj")}.click()`); await until("the chat", has("hello from the owner")); ok("the chat");
let t = Date.now(); await say("good morning"); await until("on its way", has("good morning"), 2); await until("the answer", has("got it")); ok(`a message there and the answer back, ${((Date.now() - t) / 1000).toFixed(1)} s`); await shot("3-chat");
if (await js(`[...document.querySelectorAll(".you")].filter((x) => x.innerText.includes("good morning")).length`) !== 1) fail("the message stands there twice"); ok("once");
await say("ask run"); await until("the permission", `document.querySelectorAll(".ask .choices button").length === 2`); await shot("4-asks"); await js(`document.querySelector(".ask .choices button").click()`);
await until("the answer arrived", has("run got key 1")); await until("the question is gone", `!document.querySelector(".ask")`); ok("a permission: yes, once");
// A picture, pasted.
await js(`(async () => { const c = document.createElement("canvas"); c.width = 2400; c.height = 1200; const g = c.getContext("2d"); g.fillStyle = "#963"; g.fillRect(0, 0, 2400, 1200); const b = await new Promise((r) => c.toBlob(r)); const d = new DataTransfer(); d.items.add(new File([b], "a.png", { type: "image/png" })); document.querySelector(".composer textarea").dispatchEvent(new ClipboardEvent("paste", { clipboardData: d, bubbles: true, cancelable: true })); })()`);
await until("the picture in the box", `!!document.querySelector(".composer img")`); await say("what is this"); await until("sent with the picture", `!document.querySelector(".composer img") && ${has("what is this")}`); await sleep(1500); if (await js(`!!document.querySelector(".strip.bad")`)) fail(await js(`document.querySelector(".strip.bad").innerText`)); await until("the picture is said, not where it lies", has("(with a picture)")); if (await js(has("/pictures/"))) fail("the path of the picture is shown"); ok("a picture"); await shot("5-picture");
await js(`${row("readonly")}.click()`); await until("reads only", has("You can read this session.")); if (await js(`!!document.querySelector(".composer textarea")`)) fail("can write"); ok("read only: no box");
await js(`${row("proj")}.click()`); await until("the chat again", has("good morning"));
console.log("owner off"); await until("says that the line broke", has("The line broke.")); await shot("6-broke"); ok("switched off: said at once");
console.log("owner on"); await until("back", `!${has("The line broke.")}`, 60); await until("with the chat", has("good morning")); ok("on again: back by itself, without words");
await say("still there?"); await until("still works", has("still there?")); ok("and it works");
console.log("owner private"); await until("private: gone", `!${row("proj")}`); await until("said", has("isn't shared any more")); await shot("7-gone"); ok("made private: gone at once");
await press("My own sessions"); await until("the own sessions", `!!document.querySelector("nav header h2") && ${has("Sessions")} && !${has("Shared with you")}`); ok("and back to the own sessions");
console.log("done"); process.exit(0);
