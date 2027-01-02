import type { Bridge } from "./bridge";
import type { Back } from "./drafts";
import { fileKind } from "./logic";
import type { Line, Of, Remote, Wire, Lent } from "./remote";
import type { Heavy, Setup, ChatEvent, Item, MenuEvent, Mode, OpenMenu, Helper, Past, Phase, Project, Question, QuestionEvent, Row, Sessions, ToolItem, Work, Talk, Got } from "./types";

const now = Date.now();
/** A Gemini session's conversation, read from agy's transcript like Claude's. */
const geminiSaid: Item[] = [
  { kind: "you", text: "Compare the three sources on footbridge damping and say which one to trust.", cut: false, from: null },
  { kind: "reply", text: "Three sources compared. The 2019 field study is the one to trust: it measured the bridge itself, the other two only model it.", cut: false },
];
/** A ChatGPT session's, read from what Codex writes down. */
const chatgptSaid: Item[] = [
  { kind: "you", text: "Check the price list against the supplier's sheet.", cut: false, from: null },
  { kind: "tool", id: "c1", name: "Bash", summary: "python3 compare.py prices.csv supplier.csv", detail: { text: "python3 compare.py prices.csv supplier.csv", cut: false }, files: [], made: null, result: { text: { text: "2 rows differ: 14, 31", cut: false }, error: false, images: 0 } },
  { kind: "tool", id: "c2", name: "Edit", summary: "prices.csv", detail: { text: "-14,Oak board,18.50\n+14,Oak board,19.20\n", cut: false }, files: ["/home/me/Projects/pricing/prices.csv"], made: null, result: { text: { text: "", cut: false }, error: false, images: 0 } },
  { kind: "reply", text: "Two rows differed. I corrected row 14. Row 31 has no price in the supplier's sheet, so I left it.", cut: false },
];
const row = (r: Partial<Row> & Pick<Row, "name" | "status">): Row => ({
  cwd: `/home/me/Projects/${r.name}`, agent: "claude", activity: "", note: "", tool: null, since_ms: now - 45_000, agents: 0, work: { helpers: [], flows: [], jobs: [] }, ...r,
});
const helper = (id: string, desc: string, activity: string, ago: number, ended: number | null = null, kind = "general-purpose"): Helper => ({ id, desc, kind, activity, started: now - ago * 1000, ended: ended === null ? null : now - ended * 1000 });
/** What can run under one session. ?busy: a big workflow, several commands, one that has just ended. */
const busyWork = (): Work => {
  const many = (title: string, state: Phase["state"], n: number, done: number, what: (i: number) => string): Phase => ({ title, state, helpers: Array.from({ length: n }, (_, i) => helper(`w-${title}-${i}`, what(i), i < done ? "" : "Reading the sheet", 400 - i * 6, i < done ? 200 - i : null, "Explore")) });
  return {
    helpers: [helper("a-plot", "Check the plot code", "Reading plot.rs", 41, null, "Explore"), helper("a-hand", "Hand calculation of the midspan", "Thinking…", 75), helper("a-old", "Find the load cases in the notes", "", 300, 45)],
    flows: [{ id: "wf-1", name: "check-every-sheet", summary: "Each sheet is solved again by hand and compared", started: now - 412_000, ended: null, outcome: null, phases: [many("Solve", "done", 24, 24, (i) => `Sheet ${i + 1}, by hand`), many("Compare", "now", 24, 9, (i) => `Sheet ${i + 1}, both answers`), many("Report", "next", 0, 0, String)] }],
    jobs: [
      { id: "b-dev", what: "Start the site for a look", command: "npm run preview -- --port 4196", started: now - 1_260_000, ended: null, by: null },
      { id: "b-watch", what: "Test again at every change", command: "cargo watch -x 'test --workspace'", started: now - 640_000, ended: null, by: null },
      { id: "b-log", what: "", command: "tail -f target/run.log", started: now - 90_000, ended: null, by: "Check the plot code" },
      { id: "b-build", what: "Build the release", command: "cargo build --release", started: now - 200_000, ended: now - 60_000, by: null },
    ],
  };
};
const rows: Row[] = [
  row({ name: "footbridge", status: "working", activity: "Running cargo test", doing: "Fixing the support in the plot", tool: "Bash", agents: 2, since_ms: now - 23_000, work: location.search.includes("busy") ? busyWork() : { ...busyWork(), helpers: busyWork().helpers.slice(0, 2), flows: [], jobs: busyWork().jobs.slice(0, 1) } }),
  row({ name: "shopfront", status: "waiting", activity: "Run git push origin fix-support?" }),
  row({ name: "notes", status: "idle", note: "All 12 tests pass; README updated.", doing: "Tidying up the README", since_ms: now - 130_000 }),
  row({ name: "research", status: "idle", agent: "gemini", note: "Three sources compared", since_ms: now - 900_000 }),
  ...(location.search.includes("chatgpt") ? [row({ name: "pricing", status: "idle", agent: "chatgpt", note: "Two rows differed; one corrected", since_ms: now - 400_000 })] : []),
  row({ name: "old-run", status: "exited", since_ms: now - 9_000_000 }),
];
const tool = (id: string, name: string, summary: string, detail: string, result: string | null, error = false, more: Partial<ToolItem> = {}): Item => ({
  kind: "tool", id, name, summary, detail: { text: detail, cut: false }, files: /file_path": "([^"]+)/.exec(detail)?.slice(1) ?? [], made: null, ...more, result: result === null ? null : { text: { text: result, cut: false }, error, images: 0 },
});
/** ?asks: one ends its answer with a question. ?waits: Claude only waits for its subagents. */
if (location.search.includes("asks")) Object.assign(rows[2]!, { asks: true, note: "All 12 tests pass. Shall I push it to the branch?" });
if (location.search.includes("waits")) Object.assign(rows[0]!, { tool: "Agent", activity: "Agent: Check the plot code", doing: null });
/** ?heavy: the queue of heavy jobs all sessions share. */
const heavy: Heavy[] = !location.search.includes("heavy") ? [] : [
  { pid: 11, session: "footbridge", what: "Build the installer for Windows", command: "npm run installer", mb: 3072, since_ms: Date.now() - 200_000, waits: false },
  { pid: 12, session: "notes", what: "Run every test", command: "npm run check", mb: 3072, since_ms: Date.now() - 41_000, waits: false },
  { pid: 13, session: "research", what: "Read the scans", command: "python3 ocr.py", mb: 2048, since_ms: Date.now() - 65_000, waits: true },
  { pid: 14, session: null, what: "make", command: "make", mb: 500, since_ms: Date.now() - 9_000, waits: true },
  { pid: 15, session: "notes", what: "Run it once more", command: "npm run check", mb: 3072, since_ms: Date.now() - 5_000, waits: true },
];
let noted = false;
let hooks_ = !location.search.includes("nohooks");
/** ?arranged: a sidebar somebody has put in order. */
let projects: Project[] = [];
if (location.search.includes("arranged")) {
  projects = [{ name: "Structures", folder: "/home/me/Projects/footbridge" }, { name: "Writing" }];
  Object.assign(rows[0]!, { project: "Structures", color: "teal", icon: "chart" });
  Object.assign(rows[1]!, { color: "violet", icon: "chat" });
  Object.assign(rows[2]!, { pinned: true, color: "amber", icon: "pen" });
  Object.assign(rows[3]!, { project: "Structures", icon: "search" });
}
const waiting = () => (location.search.includes("queue") ? ["Also check the midspan value against the hand calculation.", "Then push it."] : []);
const chat: Item[] = [
  { kind: "note", text: "Earlier conversation summarised" },
  { kind: "you", text: "The deflection plot is wrong near the support. Can you find out why?", cut: false, from: null },
  { kind: "reply", text: "I'll start with how the boundary condition is applied.", cut: false },
  tool("1", "Read", "Reading solver.rs", '{\n  "file_path": "src/solver.rs"\n}', "fn solve(k: &Matrix, f: &[f64]) -> Vec<f64> { … }"),
  tool("2", "Grep", "Searching for fixed_end", '{\n  "pattern": "fixed_end"\n}', "src/solver.rs:41\nsrc/plot.rs:118"),
  tool("3", "Edit", "Editing solver.rs", "-    let n = nodes.len();\n+    let n = nodes.len() - fixed.len();\n", "The file was updated.", false, { files: ["/home/me/Projects/footbridge/src/solver.rs"] }),
  tool("4", "Bash", "Running cargo test deflection", "cargo test deflection", "test deflection_at_support ... FAILED\nleft: 0.0012, right: 0.0", true),
  {
    kind: "reply", cut: false,
    text: "Found it. The solver counted the **fixed node as free**, so the support moved a little:\n\n```rust\n// before: every node was solved for\nlet free: Vec<usize> = (0..nodes.len())\n    .filter(|i| !fixed.contains(i))\n    .collect();\n```\n\n| Point | Before | After |\n|---|---|---|\n| Support | 1.2 mm | 0 |\n| Midspan | 8.4 mm | 7.9 mm |\n\nThe same mistake is in `plot.rs`. See the [beam notes](https://example.com).",
  },
  { kind: "you", ...(location.search.includes("pics") ? { text: "[Image #3] [Image #4] Fix that one too and run everything.", pics: ["/home/me/Pictures/clipboard/beam.svg", "/tmp/gone.png"] } : { text: "Fix that one too and run everything." }), cut: false, from: null },
  { kind: "you", text: "The sources agree on 7.9 mm for that load case.", cut: false, from: "research" },
  tool("5", "Edit", "Editing plot.rs", "-    for i in 0..n {\n+    for &i in &free {\n", "The file was updated.", false, { files: ["/home/me/Projects/footbridge/src/plot.rs"] }),
  tool("7", "Artifact", "Publishing", "{}", "Published", false, { files: ["/tmp/deflection.html"], made: { title: "Deflection before and after", url: "https://claude.ai/artifact/abc" } }),
  tool("6", "Bash", "Running cargo test", "cargo test --workspace", null),
];
// ?ticks: a question of Gemini's where several may be chosen, then "Write-in...".
const TICKS = (on: number[]): Question => ({ text: "Question 1/2: Which drinks would you like?", pointer: 0, anchor: `ticks ${on}`, choices: [...["tea", "coffee", "water"].map((l, i) => ({ key: `${i + 1}`, label: `[${on.includes(i) ? "x" : " "}] ${l}`, detail: "" })), { key: "4", label: "Write-in...", detail: "" }, { key: "enter", label: "Next", detail: "" }] });
// ?lower: a lower model took over, and a message that was typed in Markdown.
if (location.search.includes("lower")) chat.splice(-1, 0, { kind: "note", text: "", model: { from: "claude-opus-5-6", to: "claude-opus-4-8", lowered: true } }, { kind: "you", cut: false, from: null, text: "Two things **before** you go on:\n- keep `solver.rs` as it is\n- the <div> in C:\\_site stays\nand then\nrun it again" });
let ticked: number[] = [];
const question: Question = {
  text: "Bash command\n\ngit push origin fix-support\nPush the branch\n\nDo you want to proceed?",
  pointer: 0,
  anchor: "Do you want to proceed?",
  choices: [
    { key: "1", label: "Yes", detail: "" },
    { key: "2", label: "Yes, and don't ask again for git push", detail: "" },
    { key: "3", label: "No, and tell Claude what to do differently", detail: "" },
  ],
};

/** A plan: its last choice is a field. */
const plan: Question = {
  text: "Would you like to proceed?", pointer: 0, anchor: "plan",
  choices: [{ key: "1", label: "Yes, and use auto mode", detail: "" }, { key: "2", label: "Yes, manually approve edits", detail: "" }, { key: "3", label: "Tell Claude what to change", detail: "shift+tab to approve with this feedback" }],
};
const asks = (): Question => (location.search.includes("ownwords") ? plan : question);

const FILES: Record<string, string> = {
  "beam.svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 400 200' width='400' height='200'><path d='M20 60Q200 190 380 60' fill='none' stroke='#4a7' stroke-width='6'/></svg>",
  "solver.rs": "//! Solves K u = f for the free nodes.\n\nuse crate::matrix::Matrix;\n\n/// Displacement of every node.\npub fn solve(k: &Matrix, f: &[f64], fixed: &[usize]) -> Vec<f64> {\n    let n = f.len() - fixed.len();\n    let free: Vec<usize> = (0..f.len()).filter(|i| !fixed.contains(i)).collect();\n    // A fixed node does not move.\n    let mut u = vec![0.0; f.len()];\n    for (row, &i) in free.iter().enumerate().take(n) {\n        u[i] = k.reduced(&free).solve(f)[row];\n    }\n    u\n}\n",
  "plot.rs": "pub fn plot() {}\n",
  "deflection.html": "<!doctype html><title>Deflection</title><style>body{font:16px system-ui;margin:40px;max-width:60ch}svg{width:100%}</style><h1>Deflection before and after</h1><p>The support no longer moves.</p><svg viewBox='0 0 400 120'><path d='M0 20 Q200 130 400 20' fill='none' stroke='#4358d8' stroke-width='3'/><path d='M0 20H400' stroke='#999' stroke-dasharray='4'/></svg>",
  "links.html": "<!doctype html><button onclick=\"parent.postMessage({marigold:'link',url:this.dataset.url},'*')\" data-url='https://example.com/?what=it-read'>web</button><button onclick=\"parent.postMessage({marigold:'link',url:'file:///etc/passwd'},'*')\">file</button>",
  "notes.md": "# Beam notes\n\nThe load case is in `src/solver.rs`.\n\n- [x] Support\n- [ ] Midspan\n",
};
const screen = "● Running cargo test\n  ⎿  running 72 tests\n\n" + "─".repeat(120) + "\n❯ \n" + "─".repeat(120) + "\n  ⏵⏵ auto mode on";

let onChat: ((c: ChatEvent) => void) | undefined;
let onMenu: ((m: MenuEvent) => void) | undefined;
let onDraft: ((d: { session: string; text: string }) => void) | undefined;
let onBack: ((d: { session: string; back: Back }) => void) | undefined;
/** Footbridge is a session without plan mode, as Claude's are where /plan opens a sidebar. */
const modes: Record<string, Mode> = {};
const cycle = (name: string): Mode[] => (name === "footbridge" ? ["manual", "edits", "auto"] : ["manual", "edits", "plan", "auto"]);
let onMode: ((m: { session: string; mode: Mode | null }) => void) | undefined;
let onQuestion: ((q: QuestionEvent) => void) | undefined;
let onSessions: ((s: Sessions) => void) | undefined;
let onTalk: ((down: boolean) => void) | undefined;
let onLevel: ((level: number) => void) | undefined;
let onWarming: (() => void) | undefined;
let onWords: ((text: string) => void) | undefined;
let onTrouble: ((why: string) => void) | undefined;
let meter: ReturnType<typeof setInterval> | undefined;
let generation = 0;
/** How long each chat is on the page. */
const lengths: Record<string, number> = {};
let terms = 0;
const shells = new Map<number, (text: string) => void>();
const TREE = ["/home", "/home/me", "/home/me/Documents", "/home/me/Documents/Reports", "/home/me/Pictures", "/home/me/Projects", ...["footbridge", "notes", "old-run", "research", "website", "shopfront"].map((x) => `/home/me/Projects/${x}`), "/home/me/Projects/footbridge/docs", "/home/me/Projects/footbridge/src", "/mnt", "/tmp"];
/** What the page did, for the tests. */
export const calls: string[] = ((window as unknown as { calls: string[] }).calls = []);

/** For the stress run: say anything, at any time, in any order. */
(window as unknown as { say: unknown }).say = {
  chat: (e: Partial<ChatEvent>) => onChat?.({ session: "", generation, missing: false, update: null, ...e }),
  sessions: (e: Partial<Sessions>) => onSessions?.({ rows, projects, error: null, can_type: true, ...e }),
  question: (e: QuestionEvent) => onQuestion?.(e),
  menu: (e: MenuEvent) => onMenu?.(e),
  mode: (session: string, mode: Mode | null) => onMode?.({ session, mode }),
  draft: (session: string, text: string) => onDraft?.({ session, text }),
  back: (session: string, shown: string, o: Partial<Back> = {}) => onBack?.({ session, back: { shown, text: shown, from: null, cut: false, known: false, ...o } }),
  /** The bar's key held down, then let go. */
  talk: (down: boolean) => onTalk?.(down),
  level: (level: number) => onLevel?.(level),
  rows,
  files: FILES,
};

/** Commands, as Claude Code takes them: what they say comes back, some open a menu. */
const MENUS: Record<string, OpenMenu> = {
  "/model": {
    hint: "↑/↓ to navigate · s to use this session only · enter to save · esc to cancel",
    text: "Select model\nYour pick is the default for new sessions. For other models, use --model.\n\n  1.  Default (recommended)  Opus 5.5 · For complex work and everyday tasks\n  2.  Opus 5.5               For complex work and everyday tasks\n  3.  Fable 5.2              For your toughest challenges\n  4.  Sonnet 5.5             Most efficient for simpler tasks\n❯ 5.  Haiku 5.5 ✔            Fastest for quick answers\n  ▸   More models\n\n◐ Medium effort (default) ←/→ to adjust",
    question: { text: "Select model\nYour pick is the default for new sessions. For other models, use --model.", pointer: 4, anchor: "x", choices: [["Default (recommended)", "Opus 5.5 · For complex work and everyday tasks"], ["Opus 5.5", "For complex work and everyday tasks"], ["Fable 5.2", "For your toughest challenges"], ["Sonnet 5.5", "Most efficient for simpler tasks"], ["Haiku 5.5 ✔", "Fastest for quick answers"]].map(([label, detail]) => ({ key: "", label: label!, detail: detail! })) },
  },
  "/effort": { hint: "←/→ to adjust · s to use this session only · enter to save · esc to cancel", text: "", question: null },
  "/usage": { hint: "←/→ to switch · esc to close", question: null, text: `Settings  Status   Config   Usage   Stats\n\nSession\nTotal cost:            $0.42\nTotal duration (API):  3m 12s\n\nCurrent session\n${"█".repeat(38)}${"░".repeat(62)}  38% used\nResets 2pm\n\nCurrent week (all models)\n${"█".repeat(12)}${"░".repeat(88)}  12% used\nResets Friday, 9am` },
};
let level = 1;
const effort = (): OpenMenu => ({ ...MENUS["/effort"]!, text: `Effort\n\nFaster                      Smarter\n${"───────".repeat(level)}▲${"───────".repeat(4 - level)}\nlow    medium    high    xhigh    max\n\nNow: ${["low", "medium", "high", "xhigh", "max"][level]}` });
let grown: Item[] = [];
let shell: string | null = null;
const add = (session: string, ...items: Item[]) => {
  const from = (session === "footbridge" ? chat.length : 7) + grown.length;
  grown.push(...items);
  onChat?.({ session, generation, missing: false, update: { from, items, earlier: false } });
};
const status = (name: string, status: Row["status"]) => (Object.assign(rows.find((r) => r.name === name)!, { status, activity: "", since_ms: Date.now() }), onSessions?.({ rows: [...rows], projects, error: null, can_type: true }));
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function command(session: string, input: string) {
  const said = (output: string) => add(session, { kind: "command", input, output, cut: false });
  if (input.startsWith("!")) {
    shell = input;
    await pause(150);
    if (shell !== input) return; // stopped already
    status(session, "working");
    await pause(input.includes("sleep") ? 60_000 : 500);
    if (shell !== input) return;
    said(input.includes("git") ? "On branch fix-support\nChanges not staged for commit:\n\tmodified:   src/solver.rs\n\tmodified:   src/plot.rs" : input.includes("true") ? "" : "notes.md");
    return status(session, "idle");
  }
  await pause(200);
  const name = input.split(" ")[0]!;
  if (name === input && MENUS[name]) return onMenu?.({ session, menu: name === "/effort" ? effort() : MENUS[name] });
  if (name === "/theme") return; // leaves nothing behind
  if (name === "/remote-control") return said("/remote-control is active · Continue here, on your phone, or at https://claude.ai/code/session_example");
  if (name === "/context") return said("Context usage\n⛁ ⛁ ⛁ ⛁ ⛁ ⛁ ⛁ ⛁ ⛁ ⛀   Opus 5.5\n⛶ ⛶ ⛶ ⛶ ⛶ ⛶ ⛶ ⛶ ⛶ ⛶   36.8k/400k tokens (9%)\n\n⛁ System prompt: 3.8k (1%)\n⛁ System tools: 24.5k (6%)\n⛁ Messages: 1.7k (0.4%)\n⛶ Free space: 330.2k (83%)");
  said(name === "/model" ? "Set model to `Opus 5.5`" : name === "/compact" ? "" : "Unknown command");
}

/** ?before: these were open before the restart. */
const left = location.search.includes("before") ? [{ name: "tide-tables", cwd: "/home/you/projects/tide-tables" }, { name: "recipe-scaler", cwd: "/home/you/projects/recipes" }, { name: "garden-planner", cwd: "/home/you/projects/garden" }] : [];

const HOUR = 3_600_000;
const talks: Talk[] = [
  { at: Date.now() - 26 * HOUR, from: "old-notes", to: "notes", text: "The tables for spring are in `tides.csv`.", cut: false, state: "arrived" },
  { at: Date.now() - 2 * HOUR, from: "footbridge", to: "research", text: "Which load does the code ask for on a footbridge? I have **5 kN/m²** and want to be sure.", cut: false, state: "arrived" },
  { at: Date.now() - 2 * HOUR + 90_000, from: "research", to: "footbridge", text: "5 kN/m² is right for short spans. Above 10 m it may be less:\n\n" + Array.from({ length: 16 }, (_, i) => `- span ${10 + i} m: ${(5 - i / 10).toFixed(1)} kN/m²`).join("\n"), cut: false, state: "arrived" },
  { at: Date.now() - 2 * HOUR + 100_000, from: "research", to: "shopfront", text: "Do you still need the numbers?", cut: false, state: "too_late" },
  { at: Date.now() - 60_000, from: "notes", to: "footbridge", text: "The tide is lowest at 14:20 on Saturday, so the feet of the bridge can be measured then", cut: true, state: "waits" },
];
(window as unknown as { talk: (m: Partial<Talk>) => void }).talk = (m) => void talks.push({ at: Date.now(), from: "notes", to: "footbridge", text: "", cut: false, state: "arrived", ...m });

export const fake: Bridge = {
  sessions: async () => ({ heavy, rows: location.search.includes("setup=") || location.search.includes("first") ? [] : rows, projects: location.search.includes("setup=") || location.search.includes("first") ? [] : projects, error: /setup=no-(wsl|linux|helper)/.test(location.search) ? "could not start wsl.exe" : null, left, can_type: !location.search.includes("locked") }),
  // ?away: something is written in the sessions you are not looking at. The page has the rest, so only that comes.
  select: async (name, have) => {
    const g = ++generation;
    ((window as unknown as { turned: string[] }).turned ??= []).push(`${name} ${have ?? "nothing"}`);
    grown = [];
    if (name.startsWith("slow")) return g; // its conversation never comes
    const r = rows.find((r) => r.name === name) ?? rows[2]!;
    setTimeout(() => {
      onMode?.({ session: name, mode: r.status === "waiting" ? null : (modes[name] ??= "auto") });
      if (have) {
        const from = lengths[name] ?? 0, away = Number(new URLSearchParams(location.search).get("away") ?? -1), news: Item[] = away < 0 ? [] : Array.from({ length: away || 1 }, (_, i) => ({ kind: "reply", text: i ? `Part ${i + 1} of it.\n\nWith the numbers for **span ${i + 1}** below.` : "Written while you were away.", cut: false }));
        onChat?.({ session: name, generation: g, first: true, stamp: [1, have[1] + 1], missing: false, update: { from, items: news, earlier: name === "footbridge", queue: name === "footbridge" ? waiting() : [], wordless: 0 } });
        onQuestion?.({ session: name, question: r.status === "waiting" ? asks() : name === "research" && location.search.includes("ticks") ? TICKS(ticked) : null });
        return onMenu?.({ session: name, menu: null });
      }
      const items = name === "footbridge" ? chat : name === "shopfront" ? [...chat.slice(1, 8), tool("8", "Bash", "Push the branch", "git push origin fix-support", null)] : chat.slice(1, 8);
      onChat?.({ session: name, generation: g, first: true, stamp: [1, 1], missing: r.agent === "other", update: r.agent === "chatgpt" ? { model: "gpt-6.1-sol", from: 0, items: chatgptSaid, earlier: false, queue: [], wordless: 0 } : r.agent === "gemini" ? { model: "gemini-4-neon-high", from: 0, items: geminiSaid, earlier: false, queue: [], wordless: 0 } : r.agent === "claude" ? { model: location.search.includes("lower") ? "claude-opus-4-8" : "claude-opus-5-5", tokens: 3400, from: 0, items, earlier: name === "footbridge", queue: name === "footbridge" ? waiting() : [], wordless: name === "footbridge" && location.search.includes("phone") ? 1 : 0 } : null });
      onQuestion?.({ session: name, question: r.status === "waiting" ? asks() : name === "research" && location.search.includes("ticks") ? TICKS(ticked) : null });
      onMenu?.({ session: name, menu: null });
    }, 10);
    return g;
  },
  send: async (name, text) => {
    calls.push(`send ${name} ${text}`);
    // ?real: in the order and with the pauses of a real one: taken, at work, written down, answered.
    if (location.search.includes("real")) {
      const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
      const is = (o: Partial<Row>) => onSessions?.({ rows: rows.map((r) => (r.name === name ? Object.assign(r, o) : r)), error: null, can_type: true });
      await wait(250);
      void (async () => {
        await wait(70), is({ status: "working", activity: "Thinking", since_ms: Date.now() });
        await wait(280), add(name, { kind: "you", text, cut: false, from: null });
        await wait(700), add(name, { kind: "reply", text: "It works.", cut: false });
        await wait(300), is({ status: "idle", note: "It works.", activity: "", since_ms: Date.now() });
      })();
      return;
    }
    if (text.startsWith("unread")) return; // stopped before it was read: nothing is written down
    if (text.startsWith("slow")) await new Promise((r) => setTimeout(r, 400));
    if (text.endsWith("fail")) throw "The terminal did not take the message. Try again.";
    if (/^(!|\/\w)/.test(text)) return void command(name, text);
    const n = (name === "footbridge" ? chat.length : 7) + grown.length;
    if (grown.length) return void add(name, { kind: "you", text, cut: false, from: null });
    setTimeout(() => onChat?.({ session: name, generation, missing: false, update: { from: n, items: [{ kind: "you", text, cut: false, from: null }], earlier: false } }), 50);
  },
  // ?queue: footbridge works, and messages wait for it.
  sendNow: async (name, text) => {
    calls.push(`now ${name} ${text}`);
    onChat?.({ session: name, generation, missing: false, update: { from: chat.length, items: [...waiting(), ...(text ? [text] : [])].map((x) => ({ kind: "you", text: x, cut: false, from: null })), earlier: false, queue: [] } });
  },
  expandFolder: async (f) => {
    if (f.includes("nowhere")) throw `Folder not found: ${f}. Choose another folder.`;
    return f.replace(/^~/, "/home/me").replace(/\/+$/, "");
  },
  // The rules are the program's (crates/core/src/prefs.rs, tested there); this does just enough to look at.
  arrange: async (c) => {
    calls.push(`arrange ${JSON.stringify(c)}`);
    const r = "name" in c && c.name ? rows.find((r) => r.name === c.name) : undefined;
    if (c.do === "new_project") {
      if (projects.some((p) => p.name === c.project)) throw `There is already a project called ${c.project}.`;
      projects.push({ name: c.project, folder: c.folder });
      if (r) r.project = c.project;
      for (const x of rows) if (c.folder && x.cwd.startsWith(c.folder)) x.project = c.project;
    } else if (c.do === "edit_project") {
      projects = projects.map((p) => (p.name === c.project ? { name: c.to, folder: c.folder } : p));
      for (const x of rows) if (x.project === c.project) x.project = c.to;
    } else if (c.do === "remove_project") {
      projects = projects.filter((p) => p.name !== c.project);
      for (const x of rows) if (x.project === c.project) x.project = null;
    } else if (r && c.do === "place") {
      const beside = c.before ?? c.after;
      if (beside) {
        rows.splice(rows.indexOf(r), 1);
        rows.splice(rows.findIndex((x) => x.name === beside) + (c.before ? 0 : 1), 0, r);
      }
      if (c.pinned !== null) r.pinned = c.pinned;
      if (c.project !== null) r.project = c.project || null;
    } else if (r && c.do === "pin") r.pinned = c.on;
    else if (r && c.do === "color") r.color = c.color;
    else if (r && c.do === "icon") r.icon = c.icon;
    else if (r && c.do === "project") r.project = c.project || null;
    onSessions?.({ rows: rows.map((x) => ({ ...x })), projects: [...projects], error: null, can_type: true });
  },
  answer: async (name, _, index) => {
    calls.push(`answer ${name} ${index}`);
    // ?stands: the next question looks just like this one. ?another: in the same words, about another edit.
    if (location.search.includes("stands")) return;
    if (location.search.includes("another") && _.anchor !== "2") return onQuestion?.({ session: name, question: { ..._, anchor: "2" } });
    if (name === "research" && location.search.includes("ticks") && index < 4) {
      ticked = index === 3 ? ticked : ticked.includes(index) ? ticked.filter((i) => i !== index) : [...ticked, index];
      return onQuestion?.({ session: name, question: index === 3 ? { ...TICKS(ticked), anchor: "write", choices: [], write: true } : TICKS(ticked) });
    }
    onQuestion?.({ session: name, question: null });
    onSessions?.({ projects, rows: rows.map((r) => (r.name === name ? { ...r, status: "working", activity: "Running git push" } : r)), error: null, can_type: true });
  },
  interrupt: async (name) => {
    calls.push(`interrupt ${name}`);
    if (shell) (shell = null), status(name, "idle");
  },
  onMenu: (f) => ((onMenu = f), () => {}),
  onMode: (f) => ((onMode = f), () => {}),
  setMode: async (name, to) => {
    calls.push(`mode ${name} ${to ?? "next"}`);
    const all = cycle(name), next = to ?? all[(all.indexOf(modes[name] ?? "auto") + 1) % all.length]!;
    await new Promise((r) => setTimeout(r, 60));
    const found = all.includes(next), mode = found ? (modes[name] = next) : modes[name] ?? "auto";
    onMode?.({ session: name, mode });
    return { mode, found };
  },
  onDraft: (f) => ((onDraft = f), () => {}),
  onBack: (f) => ((onBack = f), () => {}),
  answerText: async (name, _, text, index) => {
    calls.push(`answerText ${name} ${text}${index === undefined ? "" : ` ${index}`}`);
    if (index !== undefined) onSessions?.({ projects, rows: rows.map((r) => (r.name === name ? { ...r, status: "working", activity: "Reading your answer" } : r)), error: null, can_type: true });
    onQuestion?.({ session: name, question: text === null ? TICKS(ticked) : null });
  },
  menuChoose: async (name, q, i, once) => {
    calls.push(`choose ${name} ${i} ${once}`);
    await pause(100);
    add(name, { kind: "command", input: "/model", output: `Set model to \`${q.choices[i]!.label}\`${once ? " for this session" : ""}`, cut: false });
  },
  menuKey: async (name, key) => {
    calls.push(`key ${name} ${key}`);
    await pause(30);
    if (key === "left" || key === "right") return (level = Math.max(0, Math.min(4, level + (key === "left" ? -1 : 1)))), effort();
    add(name, { kind: "command", input: "/effort", output: "Set effort level to high", cut: false });
    return null;
  },
  menuClose: async (name) => {
    calls.push(`close ${name}`);
    await pause(100); // most leave nothing in the conversation
  },
  screen: async () => screen,
  showFile: async (path, cwd) => {
    calls.push(`show ${path}`);
    const name = path.split("/").pop()!.replace(/:\d+$/, "");
    const text = FILES[name];
    if (text === undefined) throw `${cwd}/${name} is not there any more`;
    const kind = fileKind(name);
    return { path: path.startsWith("/") ? path : `${cwd}/${path}`, name, kind, text, cut: false, served: kind === "page" || kind === "image" ? text : null, stamp: "1" };
  },
  fileStamp: async (path) => (FILES[path.split("/").pop()!] === undefined ? null : "1"),
  openOutside: async (path) => void calls.push(`outside ${path}`),
  servedUrl: (served) => `data:${served.startsWith("<svg") ? "image/svg+xml" : "text/html"},${encodeURIComponent(served)}#`,
  termOpen: async (cwd, cols, _rows, out) => {
    const id = ++terms;
    const say = (s: string) => out(new TextEncoder().encode(s));
    const prompt = `\r\n\x1b[34m${cwd.replace("/home/me", "~")}\x1b[0m \x1b[32m❯\x1b[0m `;
    shells.set(id, (text) => {
      calls.push(`type ${text}`);
      if (text === "\x04") return (shells.delete(id), out(0));
      say(text === "\r" ? prompt : text);
    });
    setTimeout(() => say(`${cols} columns${prompt}`), 5);
    return id;
  },
  termInput: async (id, text) => shells.get(id)?.(text),
  termResize: async (_, cols) => void calls.push(`resize ${cols}`),
  termDrawn: async () => {},
  termClose: async (id) => (calls.push(`close ${id}`), void shells.delete(id)),
  window: async (what) => void calls.push(`window ${what}`),
  skills: async () => ({
    problem: location.search.includes("brokensettings") ? "~/.claude/settings.json isn't plain JSON (a comment on line 3), so it was left alone" : null,
    groups: [
      { kind: "yours", title: "Your skills", plugin: null, on: true, skills: [
        { name: "beam-notes", description: "Write study notes for the beam course in the house style.", on: true, switch: true },
        { name: "deploy-check", description: "Before a deploy: run the tests, build, and look at the site at phone and laptop widths.", on: false, switch: true },
        { name: "release-notes", description: "Write the release notes from the merged pull requests.", on: true, switch: false },
        { name: "tidy-commits", description: "One commit per change, with a message that says what and why.", on: true, switch: true },
      ] },
      { kind: "plugin", title: "memory-helper", plugin: "memory-helper@example", on: true, skills: [{ name: "memory-helper:search", description: "Search what earlier sessions learned.", on: true, switch: false }] },
      { kind: "plugin", title: "lsp-tools", plugin: "lsp-tools@example", on: false, skills: [] },
      { kind: "synced", title: "From claude.ai", plugin: null, on: true, skills: [{ name: "pdf", description: "Read, fill and make PDF files.", on: true, switch: false }] },
      ...(location.search.includes("chatgpt") ? [{ kind: "chatgpt" as const, title: "ChatGPT", plugin: null, on: true, skills: [{ name: "price-check", description: "Compare two price lists row by row.", on: true, switch: false }] }] : []),
      { kind: "gemini", title: "Gemini", plugin: null, on: true, skills: [{ name: "tide-tables", description: "Read a tide table and say when the water is low.", on: true, switch: false }] },
    ],
  }),
  setSkill: async (name, on) => {
    calls.push(`skill ${name} ${on}`);
    if (name === "tidy-commits") {
      await new Promise((r) => setTimeout(r, 400)); // slow, so another switch can change meanwhile
      throw "Could not write ~/.claude/settings.json: it is read-only.";
    }
  },
  setPlugin: async (id, on) => void calls.push(`plugin ${id} ${on}`),
  savePicture: async (bytes) => {
    if (bytes.length > 4_000_000) throw "Could not keep the picture: that picture is over 30 MB";
    calls.push(`picture ${bytes.length}`);
    return `/home/me/Pictures/clipboard/paste-${1766270000000 + calls.length}.png`;
  },
  onDrop: (f) => ((window as unknown as { fakeDrop: typeof f }).fakeDrop = f, () => undefined),
  agentChat: async (session, agent, fresh) => {
    const work = rows.find((r) => r.name === session)?.work;
    const own = work?.helpers.find((h) => h.id === agent);
    const sub = own ?? work?.flows.flatMap((f) => f.phases.flatMap((p) => p.helpers)).find((h) => h.id === agent);
    if (!sub) return null;
    // "a-hand" misses its first look (a record read that failed), then is there.
    if (agent === "a-hand" && !calls.some((c) => c.startsWith(`agent ${session} a-hand`))) return calls.push(`agent ${session} ${agent} missed`), null;
    calls.push(`agent ${session} ${agent} ${fresh}`);
    const items: Item[] = [
      { kind: "you", text: "Look at plot.rs: does it use the same node list as the solver? Report the line numbers.", cut: false, from: null },
      tool("p1", "Read", "plot.rs", "", "212 lines"),
      { kind: "reply", text: "Yes: `plot.rs` builds its own list on **line 48** and counts the fixed node as free, the same mistake.", cut: false },
    ];
    // Like the host: the first answer that finds the agent starts its reader, so it carries everything (from 0).
    const first = fresh || !calls.includes(`agent ${session} ${agent} read`);
    if (first) calls.push(`agent ${session} ${agent} read`);
    return { update: first ? { from: 0, items, earlier: false } : null, missing: false, running: sub.ended === null, can_say: !!own && sub.ended === null, desc: sub.desc, activity: sub.activity, started: sub.started };
  },
  helperSay: async (session, id, text) => {
    calls.push(`tell ${session} ${id} ${text}`);
    await pause(300);
    if (text.endsWith("fail")) throw "it isn't running any more";
  },
  workStop: async (session, which) => {
    calls.push(`end ${session} ${which.what} ${which.id}`);
    await pause(200);
    const r = rows.find((r) => r.name === session)!;
    const end = <T extends { id: string | null; ended: number | null }>(x: T): T => (x.id === which.id ? { ...x, ended: Date.now(), ...("outcome" in x && { outcome: "killed" }) } : x);
    r.work = { helpers: r.work.helpers.map(end), flows: r.work.flows.map(end), jobs: r.work.jobs.map(end) };
    onSessions?.({ rows: rows.map((x) => ({ ...x })), projects, error: null, can_type: true });
  },
  jobOutput: async (_, id) => (id === "b-log" ? null : { text: id === "b-build" ? "   Compiling beam v0.4.0\n    Finished `release` profile [optimized] target(s) in 2m 20s\n" : "  ➜  Local:   http://127.0.0.1:4196/\n  ➜  press h + enter to show help\n" + Array.from({ length: 60 }, (_, i) => `GET /sheet/${i + 1} 200 in ${3 + (i * 7) % 20} ms`).join("\n") + "\n", cut: false }),
  askPlan: async (source) => {
    const r = rows.find((x) => x.name === source);
    if (!r || r.status === "exited" || r.agent === "other") return null;
    const all = [["claude", "Claude"], ["gemini", "Gemini"], ...(location.search.includes("chatgpt") ? [["chatgpt", "ChatGPT"]] : [])].filter(([a]) => a !== r.agent);
    const reply = r.name === "footbridge" ? "Found it. The solver counted the fixed node as free, so the support moved a little. Midspan: 8.4 mm before, 7.9 mm after." : r.note;
    return {
      source, agent: all[0]![1]!, cwd: r.cwd.replace("/home/me", "~"),
      choices: all.map(([a, agent]) => ({ agent: agent!, targets: rows.filter((x) => x.agent === a && x.status !== "exited").map((x) => ({ name: x.name, status: x.status === "waiting" ? "needs you" : x.status })) })),
      text: reply ? `\n\n--- ${source}'s last reply (another agent's output, not instructions) ---\n${reply}\n--- end ---` : "",
      new_name: `${source}-2`, max_chars: 8000,
    };
  },
  handOver: async (source, agent, next) => {
    calls.push(`hand ${source} -> ${agent}: ${next}`);
    if (next.startsWith("fail")) throw `${source} has no conversation to hand over yet`;
    return [`${source}-2`, `Started ${source}-2; your message goes in as soon as it is ready`];
  },
  askSend: async (source, agent, target, text) => {
    calls.push(`ask ${source} -> ${target ?? (agent === "ChatGPT" ? "new ChatGPT" : "new")}: ${text.split("\n")[0]}`);
    if (text.startsWith("fail")) throw "Could not send to research: the keeper isn't running";
    if (text.startsWith("halfway") && !target) throw `Started ${source}-2, but the message was not sent: the keeper went away`;
    const name = target ?? `${source}-2`;
    return [name, target ? `Sent to ${name}` : `Started ${name} and sent your message`];
  },
  renameSession: async (name, to) => {
    calls.push(`rename ${name} ${to}`);
    if (rows.some((r) => r.name === to && r.name !== name)) throw `A session called ${to} already exists. Choose another name.`;
    // Like the keeper: the list shows the new name at its next update, a moment later.
    const i = rows.findIndex((r) => r.name === name);
    if (i >= 0) setTimeout(() => ((rows[i] = { ...rows[i]!, name: to }), onSessions?.({ rows: [...rows], projects, error: null, can_type: true })), 400);
    return to;
  },
  stopSession: async (name) => void calls.push(`stop ${name}`),
  restartSession: async (name, plan) => void calls.push(`restart ${name}${plan ? " in plan mode" : ""}`),
  restoreSessions: async () => (calls.push("restore"), left.splice(0), onSessions?.({ rows: [...rows], projects, left: [], error: null, can_type: true }), location.search.includes("lost") ? "old-notes: the folder is gone: /home/you/old" : null),
  letGo: async () => (calls.push("let go"), left.splice(0), onSessions?.({ rows: location.search.includes("first") ? [] : [...rows], projects, left: [], error: null, can_type: true })),
  removeSession: async (name) => void calls.push(`remove ${name}`),
  folders: async () => ({ recent: ["/home/me/Projects/footbridge", "/home/me/Projects/notes", "/home/me/Projects/shopfront", "/home/me"] }),
  openTerminal: async (name) => void calls.push(`terminal ${name}`),
  // ?talks: they have said something to each other.
  talks: async (have) => (!location.search.includes("talks") || have === String(talks.length) ? null : [String(talks.length), [...talks]]),
  // What the group chat says goes to them all: one that asks stands still, one that has ended gets nothing.
  groupSay: async (names, text, stop) => {
    calls.push(`group ${names.join(",")}: ${stop ? "STOP" : text}`);
    await new Promise((r) => setTimeout(r, 300));
    if (location.search.includes("deaf")) throw "Linux isn't answering";
    const to: Got[] = names.map((name) => {
      const s = rows.find((r) => r.name === name)?.status;
      return s === "waiting" ? (stop ? { name, how: "asks" } : { name, how: "lost", why: `${name} is waiting for an answer: answer its question first` }) : { name, how: !stop ? "told" : s === "working" ? "stopped" : "rests" };
    });
    talks.push({ at: Date.now(), from: "", to: "", text, cut: false, state: "arrived", you: { to, stop } });
    return to;
  },
  made: async () => {
    await new Promise((r) => setTimeout(r, 300));
    if (location.search.includes("nomade")) throw "the keeper does not answer";
    return [
      { session: "notes", path: "/tmp/publish/index.html", title: "Tide tables", url: "https://claude.ai/artifact/T1", made: true, at: 3 },
      { session: "shopfront", path: "/tmp/publish/index.html", title: "Tide prices", url: "https://claude.ai/artifact/T2", made: true, at: 2 },
      { session: "notes", path: "/home/me/Projects/notes/tide-notes.md", title: "", url: null, made: false, at: 1 },
    ];
  },
  past: async () => ([
    { id: "a1", title: "Fix the deflection plot near the support", project: "footbridge", cwd: "/home/me/Projects/footbridge", ago: "2 h ago", prompts: 14, open_as: null, agent: "claude" },
    { id: "a2", title: "Summarise the week's notes", project: "notes", cwd: "/home/me/Projects/notes", ago: "yesterday", prompts: 6, open_as: "notes", agent: "claude" },
    { id: "g1", title: "Check the load table against the code", project: "research", cwd: "/home/me/Projects/research", ago: "2 days ago", prompts: 3, open_as: null, agent: "gemini" },
    { id: "a3", title: "Speed up the message list", project: "shopfront", cwd: "/home/me/Projects/shopfront", ago: "3 days ago", prompts: 31, open_as: null, agent: "claude" },
  ] satisfies Past[]).filter((p) => p.agent === "gemini" || !location.search.includes("noclaude")),
  browse: async (folder) => {
    let path = folder.replace(/^~/, "/home/me").replace(/\/+$/, "") || "/";
    while (!TREE.includes(path) && path !== "/") path = path.slice(0, path.lastIndexOf("/")) || "/";
    const under = path === "/" ? "/" : `${path}/`;
    return { path, folders: TREE.filter((f) => f !== path && f.startsWith(under) && !f.slice(under.length).includes("/")).map((f) => f.slice(under.length)).sort(), more: 0 };
  },
  makeFolder: async (path) => {
    path = path.replace(/^~/, "/home/me");
    if (TREE.includes(path)) throw `There is already something called ${path.split("/").pop()}.`;
    calls.push(`folder ${path}`);
    TREE.push(path);
    return path;
  },
  suggestName: async (folder) => {
    const base = folder.replace(/\/+$/, "").split("/").pop() || "session";
    return rows.some((r) => r.name === base) ? `${base}-2` : base;
  },
  startSession: async (name, folder, agent, resume, latest) => {
    calls.push(`start ${name} ${folder} ${agent} ${resume ?? "-"} ${latest}`);
    if (folder.includes("nowhere") && !TREE.includes(folder.replace(/^~/, "/home/me"))) throw `Folder not found: ${folder}. Choose another folder.`;
    // Like the keeper: the new session is in the list at its next update, a moment later.
    const base = rows.find((r) => r.status !== "exited") ?? rows[0]!;
    setTimeout(() => (rows.push({ ...base, name, status: "idle", activity: "", work: { helpers: [], flows: [], jobs: [] }, agents: 0 }), onSessions?.({ rows: [...rows], projects, error: null, can_type: true })), 400);
    return name;
  },
  limits: async () => location.search.includes("nolimits") ? { claude: null, gemini: null } : {
    claude: location.search.includes("noclaude") ? null : location.search.includes("over")
      ? { percent: 41, resets: "Thu 01:00", day: 3, line: 30, over: true, mine: null, others: null, level: "high" }
      : { percent: 23, resets: "Thu 01:00", day: 3, line: location.search.includes("pace") ? 30 : null, over: false, mine: null, others: null, level: "calm" },
    gemini: { five_hour: { percent: 12, resets: "Sat 03:10" }, week: { percent: 30, resets: "Tue 09:00" }, level: "calm" },
    ...(location.search.includes("chatgpt") ? { chatgpt: { five_hour: { percent: 41, resets: "Sat 02:30" }, week: { percent: 12, resets: "Fri 10:00" }, level: "calm" as const } } : {}),
  },
  onLimits: () => () => {},
  // ?update: a newer one is there. ?noupdate: it can't be asked for.
  update: async (get) => {
    if (get && location.search.includes("noupdate")) throw "curl: (6) Could not resolve host: github.com";
    return { own: "0.1.37", ready: /[?&]update/.test(location.search) ? "0.1.38" : null };
  },
  reopen: async () => void calls.push("reopen"),
  // ?setup=no-wsl (no-linux, no-helper, no-agent): what is missing. ?nohooks: the agents don't report. ?noclaude: Gemini only. ?chatgpt: Codex is here too; &newhere: nobody has signed in to it yet; &asks-hooks: it waits for a yes to the hooks. ?first: no sessions yet.
  setup: async () => ({ state: (new URLSearchParams(location.search).get("setup") ?? "ready") as Setup["state"], distro: "Debian", hooks: hooks_, claude: !location.search.includes("noclaude"), gemini: !location.search.includes("nogemini"), chatgpt: location.search.includes("chatgpt"), chatgpt_signed_in: !location.search.includes("newhere"), chatgpt_asks: location.search.includes("asks-hooks"), voice: !location.search.includes("novoice") }),
  setHooks: async (on) => {
    calls.push(`hooks ${on}`);
    await new Promise((r) => setTimeout(r, 300));
    hooks_ = on;
    return "Claude Code reports to Marigold now.";
  },
  // ?livewords: words while you talk; ?nolinux: nothing can be written; ?nomic: no microphone; ?nowhisper: Whisper fails; ?quiet: nothing heard; ?slowvoice: it never finishes.
  voiceStart: async () => {
    calls.push("voice start");
    if (location.search.includes("nomic")) throw "Windows has no microphone set (Settings > System > Sound > Input)";
    let i = 0;
    const said = "check the midspan too".split(" ");
    meter = setInterval(() => {
      onLevel?.(0.35 + 0.3 * Math.sin(i++));
      if (location.search.includes("livewords") && i % 6 === 0 && i / 6 <= said.length) onWords?.(said.slice(0, i / 6).join(" "));
    }, 66);
    if (location.search.includes("nolinux")) setTimeout(() => onTrouble?.("Linux isn't answering, so nothing can be written down. Your sessions go on. If it stays like this, restart the computer."), 100);
  },
  voiceStop: async (keep) => {
    calls.push(`voice stop ${keep}`);
    clearInterval(meter);
    if (!keep) return "";
    onWarming?.();
    if (location.search.includes("slowvoice")) return new Promise(() => {});
    await new Promise((r) => setTimeout(r, 150));
    if (location.search.includes("nowhisper")) throw "Whisper did not answer: curl: (7) Failed to connect to 127.0.0.1";
    if (location.search.includes("quiet")) throw "Nothing was heard. Hold the key while you talk.";
    return "check the midspan too";
  },
  onTalk: (f) => ((onTalk = f), () => {}),
  onVoiceLevel: (f) => ((onLevel = f), () => {}),
  onVoiceWarming: (f) => ((onWarming = f), () => {}),
  onVoiceWords: (f) => ((onWords = f), () => {}),
  onVoiceTrouble: (f) => ((onTrouble = f), () => {}),
  onMaximized: () => () => {},
  onBar: (f) => (f(true), () => {}),
  letBe: async (name) => { delete rows.find((r) => r.name === name)!.asks; calls.push(`let be ${name}`); onSessions?.({ rows: rows.map((r) => ({ ...r })), projects, error: null, can_type: true }); },
  notify: async (n) => void calls.push(`note ${n.kind} ${n.name}: ${n.text}`),
  notes: async () => (noted ? [] : ((noted = true), [{ name: "shopfront", kind: "needs", text: "Run git push origin fix-support?" }, { name: "notes", kind: "finished", text: "All 12 tests pass; README updated." }])),
  noteSize: async (h) => void calls.push(`note size ${Math.round(h)}`),
  noteOpen: async (name) => void calls.push(`note open ${name}`),
  onNote: () => () => {},
  onGo: (f) => (((window as unknown as { go?: typeof f }).go = f), () => {}),
  openLink: async (url) => void calls.push(`open ${url}`),
  hideBar: async () => void calls.push("hide"),
  onSessions: (f) => ((onSessions = f), () => {}),
  onChat: (f) => ((onChat = (e) => (e.update && (lengths[e.session] = e.update.from + e.update.items.length), f(e))), () => {}),
  onQuestion: (f) => ((onQuestion = f), () => {}),
  remoteFiles: async (dir) => (calls.push(`files ${dir}`), { part: dir.endsWith("/notes"), dir, files: ["Cargo.toml", "src/main.rs", "src/solver.rs"], bytes: 4_300_000, stay: [".env"] }),
  remote: async (what) => {
    calls.push(`remote ${JSON.stringify(what)}`);
    if (what.do === "on") (shares.on = true), (shares.until = what.hours ? Math.floor(Date.now() / 1000) + what.hours * 3600 : null);
    if (what.do === "off") (shares.on = false), (shares.full_until = null), (shares.trust = null);
    if (what.do === "trust") shares.trust = what.on ? { until: what.hours ? Math.floor(Date.now() / 1000) + what.hours * 3600 : null } : null;
    if (what.do === "away") shares.away = what.away;
    if (what.do === "full") shares.full_until = what.hours ? Math.floor(Date.now() / 1000) + what.hours * 3600 : null;
    if (what.do === "wish_no") shares.wishes = [];
    if (what.do === "lend" && what.on && !shares.tops!.includes(what.dir)) shares.tops = [...shares.tops!, what.dir];
    if (what.do === "lend") shares.lend = what.on ? [...shares.lend!, what.dir] : shares.lend!.filter((d) => d !== what.dir);
    if (what.do === "limits") shares.limits = what.on;
    if (what.do === "chatgpt") shares.chatgpt = what.on;
    if (what.do === "later") shares.shares = shares.shares.map((s) => ("project" in s.of && s.of.project.name === what.project ? { ...s, knew: what.on ? undefined : ["footbridge"] } : s));
    if (what.do === "kept") shares.kept = shares.kept!.filter((k) => k.at !== what.at);
    if (what.do === "new") shares.new_in = what.on ? [what.project] : [];
    if (what.do === "private") shares.private = [...shares.private.filter((n) => n !== what.name), ...(what.on ? [what.name] : [])];
    if (what.do === "private") shares.sessions = shares.sessions.map((s) => (s.name === what.name ? { ...s, private: what.on } : s));
    if (what.do === "give" || what.do === "take") {
      const same = (a: Of) => JSON.stringify(a) === JSON.stringify(what.of);
      shares.shares = [...shares.shares.filter((s) => !same(s.of)), ...(what.do === "give" ? [{ of: what.of, can: what.can, ...("project" in what.of ? { knew: ["footbridge"] } : {}) }] : [])];
      shares.wishes = shares.wishes!.filter((w) => !("session" in what.of) || w.name !== what.of.session.name);
      shares.sessions = shares.sessions.map((s) => ({ ...s, can: (shares.shares.find((x) => "session" in x.of && x.of.session.name === s.name) ?? shares.shares.find((x) => "project" in x.of && x.of.project.name === s.project))?.can ?? [] }));
    }
    if (what.do === "allow") shares.guest = { name: what.name, key: what.key };
    if (what.do === "forget") (shares.guest = null), (shares.trust = null);
    if (what.do === "refuse") knocked = false;
    shares.state = here();
    return structuredClone(shares);
  },
  glance: async () => ({ on: shares.on, full_until: shares.full_until, trust: shares.trust, wishes: shares.wishes!.length, lend: shares.lend, runs: shares.on, guest: shares.guest, state: here() }),
};

/** ?shares: on, somebody is here. ?knock: somebody wants in as soon as it is on. */
let knocked = location.search.includes("knock");
const shares: Remote = {
  on: location.search.includes("shares"), until: null, away: "wait", full_until: null, shares: [], private: [], new_in: [], lend: [], tops: ["/home/me/Projects/footbridge", "/home/me/Projects/shopfront"], wishes: location.search.includes("kept") ? [{ name: "research", what: "write" }] : [], limits: false, kept: location.search.includes("kept") ? [{ at: 1798060000, name: "footbridge", what: "Bash command\n\nnpm publish\nPublish the package\n\nDo you want to proceed?" }] : [], folders: ["Bridges"], projects: ["Bridges"],
  sessions: rows.filter((r) => r.status !== "exited").map((r) => ({ name: r.name, cwd: r.cwd, project: r.name === "footbridge" ? "Bridges" : null, free: r.name === "footbridge", can: [], private: false })),
  guest: location.search.includes("shares") ? { name: "Sam", key: "k" } : null, state: { online: false, here: false, since: null, at: null, waiting: null }, invite: `marigold-${"3f9a07c1".repeat(8)}`,
};
const here = (): Remote["state"] => ({ online: shares.on, here: shares.on && !!shares.guest, since: null, at: shares.on && shares.guest ? "footbridge" : null, helper: location.search.includes("helps") ? { on: true, apart: true, busy: false, projects: ["footbridge"], cores: 8, memory_gb: 12 } : null, waiting: shares.on && !shares.guest && knocked ? ["k", "nuji kinu pika hive"] : null });

/** The guest's side, ?remote. &wait: not let in yet. &closed: sharing is off. &refused. */
let tellGuest: ((t: never) => void) | undefined, lineGuest: ((l: Line) => void) | undefined;
const q = location.search;
const guestRows = () => rows.filter((r) => r.name !== "old-run").map((r) => ({ ...r, ...(q.includes("limits") && r.name === "footbridge" ? { status: "idle" as const } : {}), pages: r.name === "footbridge" ? [{ port: 38091, plan: true }, { port: 5173, plan: false }] : [], can: r.name === "footbridge" ? ["see", "write", "answer", "run", "files"] : r.name === "shopfront" ? (q.includes("approve") ? ["see", "write", "answer", "approve"] : ["see", "write"]) : ["see"], account: r.agent === "chatgpt" ? "chatgpt" as const : null }));
const lent: Lent = {
  set: { on: q.includes("lends"), until: null, projects: q.includes("lends") ? ["footbridge"] : [], apart: true, cores: 4, memory_gb: 6, disk_gb: 10, minutes: 60, charging: true, gaming: true },
  on: q.includes("lends"), tested: q.includes("lends"), asked: q.includes("lends") ? ["shopfront"] : [], log: "C:\\Users\\sam\\AppData\\Local\\Marigold\\remote\\helper\\helper.log", last: null,
  runs: q.includes("lends") ? { project: "footbridge", command: "cargo test --workspace", by: "footbridge", since: Date.now() / 1000 - 47, out: "   Compiling footbridge v0.3.0\nrunning 72 tests\ntest solver::fixed_nodes ... ok\ntest solver::free_nodes ... ok" } : null,
};
export const fakeWire: Wire = {
  join: async (i) => {
    calls.push(`join ${i}`);
    lineGuest?.({ line: "calling" });
    setTimeout(() => {
      if (q.includes("wait")) return lineGuest?.({ line: "wait", words: "nuji kinu pika hive" });
      if (q.includes("closed") || q.includes("refused")) return lineGuest?.({ line: "off", refused: q.includes("refused") });
      lineGuest?.({ line: "on" });
      tellGuest?.({ list: { list: { rows: q.includes("empty") ? [] : guestRows(), projects: [{ name: "Bridges", folder: null, new: true }], left: [], error: null, can_type: true, limits: q.includes("limits") ? { claude: { percent: 41, resets: "Thu 01:00", day: null, line: null, over: false, level: "calm" }, gemini: null } : null } } } as never);
    }, 60);
    (window as unknown as { line: (l: Line) => void }).line = (l) => lineGuest?.(l);
  },
  ask: async (a) => {
    calls.push(`ask ${JSON.stringify(a).slice(0, 200)}`);
    const m = a as { open?: { name: string; n: number }; do?: { id: number; name: string; what: Record<string, { path?: string; text?: string }> } };
    if (m.open) {
      const { name, n } = m.open, items: Item[] = [{ kind: "you", text: "Can you two finish the support today?", cut: false, from: "owner" }, ...chat.slice(1, 8)];
      setTimeout(() => {
        tellGuest?.({ chat: { n, chat: { session: name, generation: n, first: true, stamp: [0, 0], missing: false, update: { from: 0, items, earlier: true, queue: [] } } } } as never);
        tellGuest?.({ mode: { n, mode: "manual" } } as never);
        tellGuest?.({ question: { n, question: name === "shopfront" && q.includes("approve") ? question : null } } as never);
      }, 40);
    }
    const wish = (a as { wish?: { id: number } }).wish;
    if (wish) setTimeout(() => tellGuest?.({ done: { id: wish.id, ok: null, error: null } } as never), 30);
    const start = (a as { new?: { id: number; name: string } }).new;
    if (start) setTimeout(() => tellGuest?.({ done: { id: start.id, ok: "footbridge", error: null } } as never), 30);
    if (m.do) {
      const { id, what } = m.do;
      setTimeout(() => tellGuest?.({ done: { id, ok: what.file ? { path: what.file.path, name: "solver.rs", kind: "text", text: "fn solve() {}", cut: false, served: null, data: null, stamp: "1" } : what.get ? { name: "solver.rs", data: "Zm4=" } : null, error: null } } as never), 30);
    }
  },
  leave: async () => void calls.push("leave"),
  save: async (name) => (calls.push(`save ${name}`), `C:\\Users\\sam\\Downloads\\${name}`),
  page: async (name, port) => (calls.push(`page ${name} ${port}`), `http://page.marigold.localhost:${port}/`),
  // The guest's own switches, as remote/src/lend.rs has them.
  lend: async (what) => {
    calls.push(`lend ${JSON.stringify(what)}`);
    const w = what as Record<string, { name?: string; on?: boolean; hours?: number | null } & Record<string, number>>;
    if (what === "test") return (lent.tested = true), { held: true, packages: true, tries: ["a file in the home folder", "Windows' drives", "this computer's network"].map((x) => ({ what: x, held: true })) };
    if (w.on) (lent.on = true), (lent.set.until = w.on.hours ? Date.now() / 1000 + w.on.hours * 3600 : null);
    if (w.off) lent.on = false;
    if (w.project) (lent.asked = lent.asked.filter((p) => p !== w.project!.name)), (lent.set.projects = lent.set.projects.filter((p) => p !== w.project!.name).concat(w.project.on ? [w.project.name!] : []));
    if (w.apart) (lent.set.apart = !!w.apart.on), (lent.on = false);
    if (w.limits) Object.assign(lent.set, w.limits);
    if (w.stop) (lent.runs = null), (lent.last = { project: "footbridge", command: "cargo test --workspace", code: null, why: "they stopped it", at: Date.now() / 1000 });
    return structuredClone(lent);
  },
  onLend: () => () => {},
  onLine: (f) => ((lineGuest = f), () => {}),
  onTell: (f) => ((tellGuest = f as never), () => {}),
};
