// How things move, as strips of four pictures. With `npm run preview` open in another window:
// node ~/.claude/skills/not-vibe-coded/scripts/film.mjs film.plan.mjs shots/film
const url = "http://127.0.0.1:4196/";
const go = (p, name) => p.locator(`nav button[aria-label^="${name}"]`).first().click();
const beam = async (p) => { await go(p, "footbridge"); await p.getByText("Found it.").waitFor(); };
const rows = (p, f, n = "footbridge") => p.evaluate(([f, n]) => window.say.sessions({ rows: window.say.rows.map((r) => (r.name === n ? { ...r, ...f } : r)) }), [f, n]);
const more = async (p, item) => { await beam(p); await p.getByRole("button", { name: /^More for/ }).click(); await p.getByRole("menuitem", { name: item }).click(); await p.getByRole("dialog").waitFor(); };
const chat = (p, items) => p.evaluate((items) => window.say.chat({ session: "footbridge", update: { from: 2, items, earlier: false } }), items);
export default [
  { name: "row-needs-you", url, clip: "nav", do: beam, move: (p) => rows(p, { status: "waiting", activity: "Allow Edit?" }, "research") },
  { name: "row-done", url, clip: "nav", do: beam, move: (p) => rows(p, { status: "idle", activity: "" }) },
  { name: "project-folds", url: `${url}?arranged`, clip: "nav", do: beam, move: (p) => p.locator("nav button.part-head").first().click() },
  { name: "menu-in", url, do: beam, move: (p) => p.getByRole("button", { name: /^More for/ }).click() },
  { name: "dialog-in", url, do: async (p) => { await beam(p); await p.getByRole("button", { name: /^More for/ }).click(); }, move: (p) => p.getByRole("menuitem", { name: "Rename" }).click() },
  { name: "dialog-out", url, do: (p) => more(p, "Rename"), move: (p) => p.keyboard.press("Escape") },
  { name: "agent-in", url, do: beam, move: (p) => p.locator("nav button.sub").first().click() },
  { name: "agent-out", url, do: async (p) => { await beam(p); await p.locator("nav button.sub").first().click(); await p.getByRole("dialog").waitFor(); }, move: (p) => p.keyboard.press("Escape") },
  { name: "beside", url, width: 1440, height: 900, do: beam, move: (p) => p.getByRole("button", { name: /^Files/ }).click() },
  { name: "cover-in", url, width: 760, height: 760, do: beam, move: (p) => p.getByRole("button", { name: /^Files/ }).click() },
  { name: "cover-out", url, width: 760, height: 760, do: async (p) => { await beam(p); await p.getByRole("button", { name: /^Files/ }).click(); await p.locator(".cover").waitFor(); }, move: (p) => p.keyboard.press("Escape") },
  { name: "sent", url, clip: "main", do: async (p) => { await go(p, "notes"); await p.getByRole("textbox").fill("Check the midspan too"); }, move: (p) => p.getByRole("button", { name: "Send" }).click() },
  { name: "comes", url, clip: "main", do: async (p) => { await beam(p); await chat(p, [{ kind: "you", text: "Which node was it?", cut: false, from: null }]); await p.getByText("Which node").waitFor(); }, move: (p) => p.evaluate(() => window.say.chat({ session: "footbridge", update: { from: 3, items: [{ kind: "reply", text: "Node 4, the one at the wall. It was counted as **free**, so it moved by 0.42 mm.\n\nI fixed the filter and ran the tests again.", cut: false }], earlier: false } })) },
  { name: "question", url, clip: "main", do: beam, move: (p) => go(p, "shopfront") },
  { name: "steps", url, clip: "main", do: beam, move: (p) => p.getByRole("button", { name: /edited 1 file, read 1 file/ }).click() },
  { name: "latest", url, clip: "main", do: async (p) => { await beam(p); await p.getByRole("log").hover(); }, move: async (p) => { await p.mouse.wheel(0, -900); await p.getByRole("button", { name: "Latest" }).waitFor(); } },
  { name: "bar", url: `${url}?bar`, width: 640, height: 132, do: (p) => p.getByRole("textbox").waitFor(), move: (p) => p.getByRole("combobox").selectOption("footbridge") },
];
