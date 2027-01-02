import { expect, test, vi } from "vitest";
vi.mock("./bridge", () => ({ bridge: {} }));
vi.stubGlobal("sessionStorage", { getItem: () => null, setItem: () => {} });
import { atName, inGroup, applyUpdate, asked, grouped, bareCommand, baseName, blocks, cards, changed, changes, commandIn, fileKind, fitFont, initials, looksLikeFile, modelName, outputs, parts, pressed, since, stripVerb, toolsLine, found, windowsToWsl, middle, middles, places, quiet, readable, sinceYours, statusLine, needs, seen, waitsFor, loweredFrom, short, unmarked, noteText } from "./logic";
import { indented } from "./markdown";
import { t } from "./words";
import orbit from "./orbit.svg?raw";
import rust from "../../crates/core/src/prefs.rs?raw";
import { drop, ordered, sections, step } from "./arrange";
import { ICONS } from "./icons";
import { asCommand, began, came, ended, leave, goingIn as goingOf, menuKeys, suggest, went } from "./commands";
import { bridge } from "./bridge";
import { draft, isIt, isMine, renamed, sendDraft, setDraft, showsIt, stillOnWay, withPaths, type OnWay } from "./drafts";
import type { Flow, Helper, Item, Row, Talk, ToolItem } from "./types";
import { change, follow, type Sound } from "./sounds";
import { lively, VERBS, verb } from "./verbs";
import { emojiAt, findEmoji, written, type Emoji } from "./emoji";
import emoji from "./data/emoji.json";

const tool = (name: string, summary = ""): ToolItem => ({ kind: "tool", id: name + summary, name, summary, detail: { text: "", cut: false }, files: [], made: null, result: null });
test("a command without what comes before it", () => {
  expect(bareCommand("cd ~/a; export X=1 && cargo test -q")).toBe("cargo test -q");
  expect(bareCommand("# why\nS=/tmp/x; ls")).toBe("ls");
  expect(bareCommand("cd /tmp")).toBe("cd /tmp");
  expect(bareCommand('cd "$(pwd)"; ls')).toBe('cd "$(pwd)"; ls');
});
const reply = (text: string): Item => ({ kind: "reply", text, cut: false });

test("a message is on its way until it is seen, also when Claude writes the picture in it another way", () => {
  const way = (text: string, queued = true): OnWay => ({ id: 1, text, at: 1000, after: 1, queued });
  const you = (text: string): Item => ({ kind: "you", text, cut: false, from: null });
  const pic = way("Is this right?\n\n/home/me/Pictures/clipboard/paste-17.png");
  expect(stillOnWay([pic], [you("a")], [], 2000)).toEqual([pic]);
  expect(stillOnWay([pic], [you("a")], ["[Image #10] Is this  right?"], 2000)).toEqual([]);
  expect(stillOnWay([way("Look\n\n'/home/me/my pics/a b.png'\n/p/c.jpg")], [], ["[Image #1] [Image #2] Look"], 2000)).toEqual([]);
  expect(stillOnWay([pic], [you("a")], ["Is that right?"], 2000)).toEqual([pic]);
  expect(stillOnWay([way("b", false)], [you("a"), you("b")], [], 2000)).toEqual([]);
  expect(stillOnWay([pic], [you("a")], [], 40_000)).toEqual([]);
  // Gemini's queue cuts a long one, and becomes one message.
  const long = way("Second: a rather long message that does not fit");
  expect(stillOnWay([long], [], ["Second: a rather long mess..."], 2000)).toEqual([]);
  expect(stillOnWay([way("First"), long], [you("a"), you("First\n  Second: a rather long message that does not fit")], [], 2000)).toEqual([]);
});
test("what you say while the advisor is asked doesn't hide it; being asked again does", () => {
  const ask = (until_ms: number | null): Item => ({ kind: "advice", model: null, since_ms: 1, until_ms, failed: false, text: null });
  const you: Item = { kind: "you", text: "and this", cut: false, from: null };
  expect(blocks([ask(null), you]).length).toBe(2);
  expect(blocks([ask(null), tool("Read"), ask(9)]).length).toBe(2);
});
test("a model is called what people call it", () => {
  expect(["claude-opus-5-5", "claude-haiku-4-5-20251001", "claude-sonnet-5", "claude-fable-5-2[1m]", "gemini-4-neon", "gpt-6.1-sol", "gpt-7"].map(modelName)).toEqual(["Opus 5.5", "Haiku 4.5", "Sonnet 5", "Fable 5.2", "Gemini 4 Neon", "GPT-6.1 Sol", "GPT-7"]);
});
test("tool calls in a row fold into one line", () => {
  const b = blocks([reply("a"), tool("Bash"), tool("Edit", "x.rs"), reply("b"), tool("Read")]);
  expect(b.map((x) => x.kind)).toEqual(["item", "tools", "item", "tools"]);
});
test("the line counts files once and says one call in full", () => {
  expect(toolsLine([tool("Bash"), tool("Bash"), tool("Edit", "a"), tool("Edit", "a"), tool("Read", "b")])).toBe("Ran 2 commands, edited 1 file, read 1 file");
  expect(toolsLine([tool("Bash", "Running cargo test")])).toBe("Ran cargo test");
  expect(toolsLine([tool("mcp__notion__fetch")])).toBe("fetch");
  expect(stripVerb("Editing app.rs")).toBe("app.rs");
  const read = (path: string) => ({ ...tool("Read", baseName(path)), files: [path] });
  expect(toolsLine([read("/a/plot.PNG")])).toBe("Looked at plot.PNG");
  expect(toolsLine([read("/a/plot.png"), read("/a/b.jpg"), read("/a/b.md"), read("/a/icon.svg")])).toBe("Read 2 files, looked at 2 pictures");
  const bash = (summary: string, text: string) => toolsLine([{ ...tool("Bash", summary), detail: { text, cut: false } }]);
  expect(bash("cargo test --work…", "cargo test --workspace\n")).toBe("Ran cargo test --work…");
  expect(bash("Run the tests", "cargo test")).toBe("Run the tests");
  expect(bash("cargo test --work…", "cd app; cargo test --workspace")).toBe("Ran cargo test --work…");
});
test("an update replaces the end and keeps what came before", () => {
  const a = [reply("1"), tool("Bash"), reply("old")];
  const next = applyUpdate(a, { from: 1, items: [reply("2")], earlier: false });
  expect(next).toEqual([reply("1"), reply("2")]);
  expect(next[0]).toBe(a[0]);
});
test("a session keeps its place when it begins and when it finishes; one that needs you comes first, one that ended goes last", () => {
  const row = (name: string, status: Row["status"]) => ({ name, status }) as Row;
  expect(ordered([row("a", "idle"), row("b", "working"), row("c", "waiting"), row("d", "exited"), row("e", "working")]).map((r) => r.name)).toEqual(["c", "a", "b", "e", "d"]);
  expect(ordered([row("a", "working"), row("b", "idle"), row("c", "working")]).map((r) => r.name)).toEqual(["a", "b", "c"]);
});
test("small labels", () => {
  expect([initials("beam-lift"), initials("notes"), initials("a")]).toEqual(["BL", "NO", "A"]);
  expect([since(1000, 6000), since(1, 3_600_001), since(null, 5)]).toEqual(["5s", "1h", ""]);
});

const made = (name: string, files: string[], more: Partial<ToolItem> = {}): ToolItem => ({ kind: "tool", id: files.join() + name, name, summary: "", detail: { text: "", cut: false }, files, made: null, result: { text: { text: "", cut: false }, error: false, images: 0 }, ...more });

test("cards: each thing once, with the title and link it got", () => {
  const list = cards([
    made("Write", ["/p/a.html"]),
    made("Write", ["/p/notes.md"]),
    made("Artifact", ["/p/a.html"], { made: { title: "Sheet", url: "https://claude.ai/artifact/x" } }),
    made("Artifact", ["/p/a.html"], { made: { title: "", url: null } }),
    made("Write", ["/p/a.html"]),
    made("Artifact", ["/p/b.html"], { made: { title: "B", url: null }, result: null }),
    made("Write", ["/p/c.html"], { result: { text: { text: "", cut: false }, error: true, images: 0 } }),
  ]);
  expect(list).toEqual([{ path: "/p/a.html", title: "Sheet", url: "https://claude.ai/artifact/x", made: true }]);
});

test("outputs: made things first, then each changed file once, newest first", () => {
  const o = outputs([made("Edit", ["/p/x.rs"]), made("Read", ["/p/r.rs"]), made("SendUserFile", ["/p/1.png", "/p/2.pdf"], { made: { title: "", url: null } }), made("Edit", ["/p/y.rs"]), made("Edit", ["/p/x.rs"])]);
  expect(o.made.map((m) => m.title)).toEqual(["2.pdf", "1.png"]);
  expect(o.files.map((m) => m.title)).toEqual(["x.rs", "y.rs"]);
});

test("looksLikeFile: names of files, not other code", () => {
  const known = new Set(["solver.rs", "Cargo.toml"]);
  for (const yes of ["src/x.rs", "src/x.rs:12", "src/x.rs:12:3", "/home/a/b.md", "~/n.md", "../a/b.ts", "solver.rs", "solver.rs:41", "docs/PLAN-next.md"]) expect(looksLikeFile(yes, known), yes).toBe(true);
  for (const no of ["x.rs", "npm run build", "a/b", "https://a.b/c.html", "foo()", "Vec<f64>", "1/2.5", "and/or", "user.name", "", "/", "a".repeat(300) + "/x.rs"]) expect(looksLikeFile(no, known), no).toBe(false);
});

test("fitFont: the widest line fits, within reason", () => {
  const line = "─".repeat(100);
  expect(fitFont(line, 780)).toBe(13);
  expect(fitFont(line, 9000)).toBe(14);
  expect(fitFont(line, 720)).toBe(12);
  expect(fitFont(line, 100)).toBe(9);
  expect(fitFont("", 0)).toBe(9);
  expect(fitFont(line, 720) * 100 * 0.6).toBeLessThanOrEqual(720);
});

test("baseName and fileKind", () => {
  expect(["/a/b.rs", "b.rs", "C:\\x\\y.PNG", "/a/b/"].map(baseName)).toEqual(["b.rs", "b.rs", "y.PNG", "b"]);
  expect(["a.HTML", "a.md", "a.svg", "a.pdf", "a", ".env"].map(fileKind)).toEqual(["page", "markdown", "image", "pdf", "text", "text"]);
});

test("parts: nothing is lost, code blocks and lists stay whole", () => {
  const code = "```js\n" + "a;\n\n".repeat(50) + "```\n";
  const text = "# A\n\ntext\n\n" + code + "\n- one\n\n- two\n\n## B\n\nmore\n" + "~~~\n```\n\nx\n~~~\n\nend";
  for (const size of [1, 50, 10_000]) {
    const p = parts(text, size);
    expect(p.join("")).toBe(text + "\n");
    expect(p.filter((x) => (x.match(/^```/gm) ?? []).length % 2 && !x.includes("~~~"))).toEqual([]);
    expect(p.some((x) => x.startsWith("- two") || x.startsWith("x\n~~~"))).toBe(false);
  }
  expect(parts(text, 1).length).toBeGreaterThan(4);
});

test("pressed: the same shortcut on every keyboard layout", () => {
  expect(pressed({ key: "k", code: "KeyK" })).toBe("k");
  expect(pressed({ key: "ق", code: "KeyR" })).toBe("r");
  expect(pressed({ key: "o", code: "KeyS" })).toBe("o"); // Dvorak: the letter typed counts
  expect(pressed({ key: "ذ", code: "Backquote" })).toBe("`");
  expect(pressed({ key: "ز", code: "Period" })).toBe(".");
  expect(pressed({ key: "v", code: "Period" })).toBe("v"); // Dvorak again
  expect(pressed({ key: "1", code: "Digit1" })).toBe("1");
});

test("a question is its last line, and the rest is what it is about", () => {
  expect(asked("Bash command\n\nrm x\n\nDo you want to proceed?")).toEqual({ title: "Do you want to proceed?", kind: "Bash command", about: "rm x" });
  expect(asked("Do you trust this folder?\n/home/a")).toEqual({ title: "", kind: "", about: "Do you trust this folder?\n/home/a" });
  expect(asked("Sure?")).toEqual({ title: "Sure?", kind: "", about: "" });
  expect(asked("Edit file\nsrc/a.rs\n\n  x\nOk?")).toEqual({ title: "Ok?", kind: "", about: "Edit file\nsrc/a.rs\n\n  x" });
  expect(asked("x".repeat(500) + "?").title).toBe("");
  expect(asked("")).toEqual({ title: "", kind: "", about: "" });
});

test("an edit shows only what changed, with the lines around it", () => {
  const signs = (t: string, cut = false) => changed(t, cut).map((l) => l.sign + l.text);
  expect(signs("-a\n-b\n-c\n+a\n+x\n+c\n")).toEqual([" a", "-b", "+x", " c"]);
  expect(signs("-a\n-b\n+a\n", true)).toEqual([" a", "-b"]);
  expect(signs("-same\n+same\n")).toEqual([" same"]);
  expect(signs("-a\n-a\n+a\n")).toEqual([" a", "-a"]);
  expect(signs("+new\n+\n")).toEqual(["+new", "+"]);
  expect(signs('{\n  "edits": []\n}')).toEqual([]);
  expect(signs("")).toEqual([]);
});

test("changes: every edit of a file together, the last file first, nothing that failed", () => {
  const edit = (path: string, text: string, more: Partial<ToolItem> = {}) => made("Edit", [path], { detail: { text, cut: false }, ...more });
  const c = changes([edit("/a", "-1\n+2\n"), edit("/b", "+x\n"), edit("/a", "-3\n+4\n+5\n"), edit("/c", "+no\n", { result: null })]);
  expect(c.map((x) => [x.path, x.edits.length, x.add, x.del])).toEqual([["/a", 2, 3, 2], ["/b", 1, 1, 0]]);
});

test("the search finds words as they are, not letters that happen to be there", () => {
  const it = ["shopfront", "/home/me/Projects/shopfront"];
  expect([found("shop", it), found("projects front", it), found("", it)]).toEqual([1, 0.5, 1]);
  expect([found("zzzz", it), found("shop beam", it)]).toEqual([0, 0]);
});

test("Arabic: questions, digits and search", () => {
  expect(asked("أمر Bash\n\nrm x\n\nهل تريد المتابعة؟")).toEqual({ title: "هل تريد المتابعة؟", kind: "أمر Bash", about: "rm x" });
  expect([pressed({ key: "٣", code: "Digit3" }), pressed({ key: "۴", code: "Digit4" })]).toEqual(["3", "4"]);
  expect([found("اعدادات", ["إعدادات"]), found("مكتبه", ["مكتبة"]), found("طي", ["طيّ الشريط"]), found("x", ["مكتبة"])]).toEqual([1, 1, 1, 0]);
});

test("the command of a question is the one in the chat, or none", () => {
  const bash = (text: string, more: Partial<ToolItem> = {}): ToolItem => ({ ...tool("Bash"), detail: { text, cut: false }, ...more });
  const push = bash("git push origin fix-support");
  expect(commandIn("git push origin fix-support\nPush the branch", [push])).toEqual({ command: "git push origin fix-support", rest: "Push the branch" });
  // The terminal broke a long line, and took the spaces in front of another.
  const long = bash("cargo test --workspace --all-features\nif true; then\n    echo done\nfi");
  expect(commandIn("cargo test --workspace\n--all-features\nif true; then\necho done\nfi\nRun it all", [long])).toEqual({ command: long.detail.text, rest: "Run it all" });
  expect(commandIn("git push origin fix-support", [bash("git push"), push])!.command).toBe("git push origin fix-support");
  // Only the beginning of it, another one, one that ran, one that was cut, another tool.
  expect(commandIn("git push origin fix-support", [bash("git push")])).toBeUndefined();
  expect(commandIn("rm -rf x", [push])).toBeUndefined();
  expect(commandIn("rm x", [bash("rm x", { result: { text: { text: "", cut: false }, error: false, images: 0 } })])).toBeUndefined();
  expect(commandIn("rm x", [bash("rm x", { detail: { text: "rm x", cut: true } }), bash(""), { ...push, name: "Edit" }])).toBeUndefined();
});

test("files dropped on the Windows window arrive as the paths Claude sees in WSL", () => {
  expect(windowsToWsl("C:\\Users\\a\\my file.png")).toBe("/mnt/c/Users/a/my file.png");
  expect(windowsToWsl("\\\\wsl.localhost\\Debian\\home\\a\\x.txt")).toBe("/home/a/x.txt");
  expect(windowsToWsl("\\\\wsl$\\Debian\\home")).toBe("/home");
  expect(windowsToWsl("D:\\")).toBe("/mnt/d");
  expect(windowsToWsl("/home/a/x")).toBe("/home/a/x");
});

const at = (name: string, status: Row["status"], more: Partial<Row> = {}) => ({ name, status, ...more }) as Row;
const list = [at("a", "idle"), at("b", "working", { project: "P" }), at("c", "waiting", { project: "P" }), at("d", "exited", { project: "P" }), at("e", "idle", { project: "P" }), at("f", "idle", { pinned: true, project: "P" }), at("g", "idle")];
const parts2 = sections(list, [{ name: "P" }, { name: "Empty" }]);

test("the sidebar's parts: waiting, pinned, projects, the rest", () => {
  expect(parts2.map((s) => [s.key, s.rows.map((r) => r.name).join("")])).toEqual([["waiting", "c"], ["pinned", "f"], ["project P", "bed"], ["project Empty", ""], ["rest", "ag"]]);
});
test("a step stays inside its part", () => {
  expect(step(parts2, "e", -1)).toMatchObject({ do: "place", name: "e", before: "b", after: null });
  expect(step(parts2, "a", 1)).toMatchObject({ after: "g" });
  expect(step(parts2, "e", 1)).toBeNull(); // below it are the ones that ended
  expect(step(parts2, "a", -1)).toBeNull();
  expect(step(parts2, "f", 1)).toBeNull();
});
test("letting go: where it lands and what it joins", () => {
  expect(drop(parts2, "a", "project P", "e", true)).toEqual({ do: "place", name: "a", before: null, after: "e", pinned: false, project: "P" });
  expect(drop(parts2, "a", "project Empty", null, false)).toMatchObject({ before: null, after: null, project: "Empty" });
  expect(drop(parts2, "a", "pinned", "f", false)).toMatchObject({ before: "f", pinned: true, project: null });
  expect(drop(parts2, "b", "rest", "a", false)).toMatchObject({ before: "a", pinned: false, project: "" });
  expect(drop(parts2, "a", "waiting", "c", false)).toBeNull();
  expect(drop(parts2, "a", "rest", "g", false)).toBeNull(); // it is there already
  expect(drop(parts2, "a", "rest", "a", true)).toBeNull();
});
test("the icons are the ones a session can pick", () => {
  const names = [...rust.slice(rust.indexOf("pub const ICONS"), rust.indexOf("];", rust.indexOf("pub const ICONS"))).matchAll(/"([a-z]+)"/g)].map((m) => m[1]);
  expect(Object.keys(ICONS)).toEqual(names);
});

test("what is a command, and what only looks like one", () => {
  expect(asCommand("!ls -la ")).toEqual({ shell: true, name: "!", input: "! ls -la" });
  expect(asCommand("/effort  high")).toEqual({ shell: false, name: "/effort", input: "/effort high" });
  expect(asCommand("/memory-helper:search beams")?.name).toBe("/memory-helper:search");
  for (const s of ["/home/me/notes.md is wrong", "!", "/", "see /context", "3 / 4"]) expect(asCommand(s), s).toBeNull();
  expect(withPaths("! cat", ["/tmp/a b.txt"])).toBe("! cat '/tmp/a b.txt'");
  expect(withPaths("look", ["/tmp/a.png"])).toBe("look\n\n/tmp/a.png");
});
test("the list finds the start of a name first, then the inside, then what it does", () => {
  const c = (name: string, what = "") => ({ name, what, takes: "", skill: false });
  const list = [c("/code-review"), c("/recap"), c("/x:review-all"), c("/export", "a preview")];
  expect(suggest("/re", list).map((x) => x.name)).toEqual(["/recap", "/x:review-all", "/code-review"]);
  expect(suggest("/review", list).map((x) => x.name)).toEqual(["/x:review-all", "/code-review", "/export"]);
  expect(suggest("/", list).length).toBe(4);
});
test("the keys of a menu come from its last line", () => {
  expect(menuKeys("↑/↓ to navigate · s to use this session only · enter to save · esc to cancel").map((k) => k.keys.join())).toEqual(["up,down", "s", "enter"]);
  expect(menuKeys("Keyboard: ↑/↓ Navigate  ←/→ Page  ctrl+f Grouped View  enter Select  f4 Delete\n  esc Go back / Clear search").map((k) => [k.keys.join(), k.label])).toEqual([["up,down", "Navigate"], ["left,right", "Page"], ["enter", "Select"]]);
  expect(menuKeys("↑/↓ Scroll · pgup/pgdown Page · esc Close").map((k) => k.label)).toEqual(["Scroll"]);
  expect(menuKeys("Keyboard: ↑/↓ Navigate  enter View output  k Kill Task").map((k) => k.keys.join())).toEqual(["up,down", "enter"]);
  expect(menuKeys("↓ to navigate · ↑ to switch tabs · / to search · esc to go back").map((k) => k.label)).toEqual(["navigate", "switch tabs"]);
});
test("a command is on its way until the chat has one more, and one that failed is gone at once", () => {
  const cmd = (input: string): Item => ({ kind: "command", input, output: "", cut: false });
  let now: string[] = [];
  const look = () => (now = goingOf("s").map((g) => g.input));
  came("s", [cmd("/context")]);
  went("s", "/usage", false, false);
  const undo = went("s", "! ls", true, false);
  look(); expect(now).toEqual(["/usage", "! ls"]);
  came("s", [cmd("/context"), reply("hi")]);
  look(); expect(now.length).toBe(2);
  came("s", [cmd("/context"), reply("hi"), cmd("/usage")]);
  look(); expect(now).toEqual(["! ls"]);
  undo(); look(); expect(now).toEqual([]);
  // One that left nothing written keeps its place, until it is written after all.
  went("s", "/usage", false, false);
  ended("s", "closed");
  went("s", "/context", false, false);
  look(); expect(now).toEqual(["/usage", "/context"]);
  const four = [cmd("/context"), reply("hi"), cmd("/usage")];
  came("s", [...four, cmd("/context")]);
  look(); expect(now).toEqual(["/usage"]);
  expect(goingOf("s")[0]!.length).toBe(3);
  leave("s"); look(); expect(now).toEqual([]);
  went("s", "/usage", false, true);
  ended("s", "closed"); // still in the queue: not begun
  expect(goingOf("s")[0]!.end).toBeNull();
  began("s"); ended("s", "closed"); expect(goingOf("s")[0]!.end).toBe("closed");
  leave("s");
  went("s", "/clear", false, false);
  came("s", [cmd("/clear")]);
  look(); expect(now).toEqual([]); // a new, shorter chat
});

test("a word while it thinks, what it does otherwise", () => {
  expect(lively("Editing app.rs", "a", 0, 0)).toBe("Editing app.rs");
  for (const only of ["", "Thinking…", "Thinking", "Thinking… (3s)"]) expect(lively(only, "a", 0, 0)).toMatch(/^[A-Z][a-z]+ing…$/);
  expect(new Set(VERBS).size).toBe(VERBS.length);
  // The same for 20 seconds, then another; none comes back before all of them were there.
  expect(verb("a", 1000, 20_999)).toBe(verb("a", 1000, 1000));
  expect(new Set(VERBS.map((_, i) => verb("a", 1000, 1000 + i * 20_000))).size).toBe(VERBS.length);
  expect(new Set(["a", "b", "c", "d"].map((n) => verb(n, 1000, 1000))).size).toBeGreaterThan(1);
});

test("each picture of the orbit has an empty edge, so none shows a sliver of the next", () => {
  for (const [, dots, width] of orbit.matchAll(/d="([^"]+)" stroke-width="([\d.]+)"/g)) for (const [, x] of dots!.matchAll(/M([\d.]+)/g)) {
    const at = Number(x) % 24, r = Number(width) / 2;
    expect(Math.min(at - r, 24 - at - r)).toBeGreaterThan(1.2);
  }
});

const one = (r: Partial<Row>): Row => ({ name: "a", cwd: "/home/me/a", agent: "claude", status: "working", activity: "Thinking…", note: "", tool: null, since_ms: 1, agents: 0, work: { helpers: [], flows: [], jobs: [] }, ...r });
const MIN = 60_000;
test("a session whose turn ended by an error says so, before what it was doing", () => {
  expect(statusLine(one({ status: "idle", failed: true, note: "rate_limit", doing: "Fixing the plot" }))).toBe("Stopped with an error: rate limit");
  expect(statusLine(one({ status: "idle", failed: true }))).toBe("Stopped with an error");
  expect(statusLine(one({ status: "idle", note: "Done." }))).toBe("Done.");
  expect(statusLine(one({ failed: true, doing: "Fixing the plot", since_ms: Date.now() }))).toBe("Fixing the plot");
});
test("nothing new for a while: later for a tool, and never while something under it runs", () => {
  expect([quiet(one({}), 4 * MIN), quiet(one({}), 4 * MIN + 2)]).toEqual([null, "step"]);
  expect([quiet(one({ activity: "Run the tests" }), 9 * MIN), quiet(one({ activity: "Run the tests" }), 11 * MIN)]).toEqual([null, "tool"]);
  // What its screen shows has no time, a guest who may not see it gets no activity, and Gemini doesn't tell of every step.
  for (const r of [{ since_ms: null }, { activity: "" }, { agent: "gemini" as const }, { status: "idle" as const }]) expect(quiet(one(r), 60 * MIN)).toBe(null);
  const runs = { started: 0, ended: null };
  expect(quiet(one({ work: { helpers: [runs as Helper], flows: [], jobs: [] } }), 60 * MIN)).toBe(null);
  expect(quiet(one({ work: { helpers: [], flows: [runs as Flow], jobs: [] } }), 60 * MIN)).toBe(null);
});
test("the part of a line that changed, when it is still the same line", () => {
  expect(middle("for i in 0..n {", "for &i in &free {")).toEqual({ old: [4, 13], now: [4, 15] });
  expect(middle("let a = 1;", "return b(c, d)")).toBe(null);
  expect(middle("    a", "    b")).toBe(null);
  const l = (s: string) => ({ sign: s[0] as "+" | "-" | " ", text: s.slice(1) });
  expect(middles([" x", "-let n = 1;", "-let m = 2;", "+let n = 3;", "+let m = 4;", " y"].map(l))).toEqual([undefined, [8, 9], [8, 9], [8, 9], [8, 9], undefined]);
  expect(middles(["-let n = 1;", "+let n = 3;", "+let m = 4;"].map(l))).toEqual([undefined, undefined, undefined]);
});
test("since your last message: not a guest's, nor another agent's", () => {
  const you = (from: string | null): Item => ({ kind: "you", text: "x", cut: false, from });
  expect(sinceYours([reply("a"), you(null), reply("b"), you("guest:Sam"), reply("c")])).toEqual([reply("b"), you("guest:Sam"), reply("c")]);
  expect(sinceYours([reply("a")])).toEqual([reply("a")]);
});
test("finding words in a message", () => {
  const cut = (text: string, typed: string) => places(text, typed).map(([a, b]) => text.slice(a, b));
  expect(cut("The support. No SUPPORT here", "support")).toEqual(["support", "SUPPORT"]);
  expect(cut("Café 😀 cafe", "cafe")).toEqual(["Café", "cafe"]);
  expect(cut("في المكتبة", "مكتبه")).toEqual(["مكتبة"]);
  expect([places("abc", " "), places("abc", "x")]).toEqual([[], []]);
  expect(readable("## Why\n**Bold** and `code` in [the plot](https://a.b/bold)")).toBe("Why\nBold and code in [the plot");
});
test("messages between sessions: by day, and together what one wrote in a row", () => {
  const m = (at: Date, from: string): Talk => ({ at: +at, from, to: "x", text: "", cut: false, state: "arrived" });
  const all = [m(new Date(2026, 0, 1, 23, 58), "a"), m(new Date(2026, 0, 2, 0, 1), "a"), m(new Date(2026, 0, 2, 0, 5), "a"), m(new Date(2026, 0, 2, 0, 6), "b"), m(new Date(2026, 0, 2, 0, 20), "b")];
  expect(grouped(all).map((d) => d.runs.map((r) => r.from + r.all.length))).toEqual([["a1"], ["a2", "b1", "b1"]]);
});
test("a name after @ is looked for, an address isn't", () => {
  expect(atName("@", 1)).toEqual({ start: 0, query: "" });
  expect(atName("ask @Foot-B now", 11)).toEqual({ start: 4, query: "foot-b" });
  expect([atName("a@b.c", 5), atName("@foot bar", 9)]).toEqual([null, null]);
  const r = (name: string, status: Row["status"], agent: Row["agent"] = "claude") => one({ name, status, agent });
  expect(inGroup([r("a", "idle"), r("b", "exited"), r("c", "waiting", "gemini"), r("d", "idle", "other")]).map((x) => x.name)).toEqual(["a", "c"]);
});
test("a sound for what is new, one at a time", () => {
  vi.useFakeTimers();
  const heard: Sound[] = [], hear = follow((s) => heard.push(s), (name) => name === "seen");
  const r = (name: string, status: Row["status"], more: Partial<Row> = {}): Row => one({ name, status, note: "Done", ...more });
  const look = (...rows: Row[]) => (hear({ rows, projects: [], error: null } as never), vi.advanceTimersByTime(100));
  const then = () => (vi.advanceTimersByTime(2000), heard.splice(0));
  look(r("a", "waiting"), r("b", "idle")); expect(then()).toEqual([]); // so it was when the window opened
  look(r("a", "working"), r("b", "working"), r("seen", "working")); expect(then()).toEqual([]);
  look(r("a", "waiting"), r("b", "idle"), r("seen", "idle")); expect(then()).toEqual(["needs"]);
  look(r("a", "working"), r("b", "working"), r("seen", "working")); look(r("a", "working"), r("b", "idle"), r("seen", "idle")); expect(then()).toEqual(["finished"]);
  look(r("a", "working"), r("b", "working"), r("seen", "working")); look(r("a", "idle"), r("b", "working"), r("seen", "idle")); look(r("a", "working"), r("b", "working")); expect(then()).toEqual([]); // for a moment only, or in front of you
  look(r("a", "idle", { note: "" }), r("b", "idle", { failed: true })); expect(then()).toEqual(["stopped"]);
  look(r("a", "idle", { note: "" }), r("b", "idle", { failed: true })); expect(then()).toEqual([]);
  vi.useRealTimers();
});

const sess = (more: Partial<Row>): Row => ({ name: "a", cwd: "/x", agent: "claude", status: "idle", activity: "", note: "", tool: null, since_ms: 1, agents: 0, work: { helpers: [], flows: [], jobs: [] }, ...more });
test("a question at the end of an answer waits for you like a menu does", () => {
  expect(t.became([{ name: "a", how: "asks", why: "2 of its subagents go on: answer it, then stop it again" }], true)).toEqual(["a waits for your answer, and 2 of its subagents go on: answer it, then stop it again"]);
  const asks = sess({ name: "q", asks: true, note: "Shall I push?" });
  expect([needs(asks), seen(asks), statusLine(asks)]).toEqual([true, "waiting", "Shall I push?"]);
  expect(sections([sess({}), asks]).map((s) => [s.key, s.rows.length])).toEqual([["waiting", 1], ["rest", 1]]);
  expect(change(sess({ name: "q", status: "working" }), asks)).toBe("needs");
  expect(change(asks, asks)).toBeNull();
  const at = (since_ms: number) => sess({ name: "q", status: "waiting", since_ms });
  expect(change(at(1), at(2))).toBe("needs");
  expect(change(at(1), at(1))).toBeNull();
});
test("Claude that waits for its subagents isn't Claude that thinks", () => {
  const h = { id: "1", desc: "x", kind: "", activity: "", started: 1, ended: null };
  const work = { helpers: [h, { ...h, ended: 5 }], flows: [], jobs: [] };
  expect(waitsFor(sess({ status: "working", tool: "Agent", work }))).toBe(1);
  for (const not of [{ status: "working", tool: null }, { status: "working", tool: "Bash" }, { status: "idle", tool: "Agent" }] as const) expect(waitsFor(sess({ ...not, work }))).toBe(0);
  expect(statusLine(sess({ status: "working", tool: "Agent", activity: "Agent: x", work }))).toBe("Waiting for 1 subagent");
});
test("lines are the file's, not the ones shown", () => {
  const tool = { kind: "tool", id: "1", name: "Write", summary: "", detail: { text: "+a\n", cut: true }, files: ["/a"], lines: [819, 3], made: null, result: { text: { text: "", cut: false }, error: false, images: 0 } } as Item;
  expect(changes([tool]).map((c) => [c.add, c.del])).toEqual([[819, 3]]);
});
test("a lower model is said for as long as it answers", () => {
  const to = (from: string, to: string, lowered: boolean): Item => ({ kind: "note", text: "", model: { from, to, lowered } });
  const down = to("claude-opus-5-6", "claude-opus-4-8", true), up = to("claude-opus-4-8", "claude-opus-5-6", false);
  expect(loweredFrom([down], "claude-opus-4-8")).toBe("claude-opus-5-6");
  expect(loweredFrom([down, up], "claude-opus-5-6")).toBeNull();
  expect(loweredFrom([], "claude-opus-4-8")).toBeNull();
});
test("short numbers", () => expect([950, 3400, 4000, 99_960, 128_400, 1_250_000].map(short)).toEqual(["950", "3.4k", "4k", "100k", "128k", "1.3M"]));
test("a list shows your words without their marks", () => {
  expect(unmarked("Two **things** in `a**b**`, ~~no~~\n# Title\n2 ** 3 ** 4")).toBe("Two things in a**b**, no\nTitle\n2 ** 3 ** 4");
});
test("emoji by their names", () => {
  const list = emoji as Emoji[];
  expect(findEmoji(list, "fir")[0]!.sign).toBe("🔥");
  expect(emojiAt("see :joy", 8)).toEqual({ start: 4, query: "joy" });
  for (const no of ["10:30", "https:aa", "a::bb", ":j", ": x"]) expect(emojiAt(no, no.length)).toBeNull();
  expect(findEmoji(list, "joy")[0]!.sign).toBe("😂");
  expect(written(list, "ha :joy: x", 8)).toEqual({ text: "ha 😂 x", cursor: 5 });
  expect(written(list, "ha :nothing_like_it:", 20)).toBeNull();
});
test("what you pasted keeps its shape, in a list and in code it had one", () => {
  expect(indented("Error\n    at foo\n\tat bar\n- a\n  b\n```\n  c\n```")).toBe("Error\n\u00a0\u00a0\u00a0\u00a0at foo\n\u00a0\u00a0\u00a0\u00a0at bar\n- a\n  b\n```\n  c\n```");
});
test("a notification is one line without marks, and not all of a long one", () => {
  expect(noteText(sess({ asks: true, note: "**Shall** I\npush `a_b`?" }), "needs")).toBe("Shall I push a_b?");
  expect(noteText(sess({ note: "x".repeat(500) }), "finished").length).toBe(200);
});

test("what the prompt showed of a message is told to be that message", () => {
  expect(showsIt("Write a\npoem", "Write a poem")).toBe(true);
  expect(showsIt("[Image #1] what is wrong here", "what is wrong here\n\n/p/a.png")).toBe(true);
  expect(showsIt("[Pasted text #2 +3 lines]", "a\nb\nc\nd")).toBe(true);
  expect(showsIt("[Pasted text #2 +30 lines]", "a\nb\nc\nd")).toBe(false);
  expect(showsIt("Something else", "Write a poem")).toBe(false);
  // Two that were stopped together: not the second alone, and both together.
  expect(showsIt("[Pasted text #1 +3 lines]\nand the tests", "and the tests")).toBe(false);
  expect(showsIt("[Pasted text #1 +3 lines]\nand the tests", "a\nb\nc\nd\nand the tests")).toBe(true);
  expect(showsIt("[Pasted text #1 +3 lines]\n[Pasted text #2 +5 lines]", "a\nb\nc\nd\n1\n2\n3\n4\n5\n6")).toBe(true);
  expect(showsIt("Look at this log:\n[Pasted text #1 +3 lines]", "a\nb\nc\nd")).toBe(false);
  expect(showsIt("[Image #1] one\n[Image #2] two", "two\n\n/p/b.png")).toBe(false);
  expect(showsIt("[Image #1] one\n[Image #2] two", "one\n\n/p/a.png\ntwo\n\n/p/b.png")).toBe(true);
  expect(showsIt("[Image #1]\n[Image #2]", "/p/b.png")).toBe(false);
});

test("what Stop took back is told to be the last one from here, or not", () => {
  const b = (shown: string, text = shown, known = true, from: string | null = null) => ({ shown, text, known, from, cut: false });
  const s = 1000;
  // Written down.
  expect(isMine(b("Continue"), "Continue with the tests", 5 * s)).toBe(false);
  expect(isMine(b("[Image #1] what is wrong", "what is wrong"), "what is wrong\n\n/p/a.png", 200 * s)).toBe(true);
  // The conversation never offers one that was answered: what it knows is right, and the last one from here can be older.
  expect(isMine(b("[Pasted text #2]", "a long line from the phone"), "answered before", s)).toBe(false);
  expect(isMine(b("[Pasted text #2 +3 lines]", "e\nf\ng\nh"), "a\nb\nc\nd", s)).toBe(false);
  // A guest's "@" and file names are typed with a space in them.
  expect(isMine(b("see @ notes and a. png"), "see @notes and a.png\n\nguest-picture:ab", s)).toBe(true);
  expect(isMine(b("[Pasted text #2 +3 lines]", "[Pasted text #2 +3 lines]", false), "a\nb\nc\nd", 300 * s)).toBe(true);
  expect(isMine(b("Continue", "Continue", false), "Continue with the tests", 300 * s)).toBe(false);
  expect(isMine(b("Continue", "Continue", true, "notes"), "Continue", s)).toBe(false);
  expect(isIt("see these\n\n/p/a.pdf\n/p/c.pdf", "see these\n\n/p/a.pdf\n/p/b.png\n/p/c.pdf")).toBe(true);
  expect(isIt("word ".repeat(1600), "word ".repeat(3000))).toBe(true);
  expect(isIt("Look at this picture.", "/p/a.png")).toBe(true);
  expect(isIt("fix a.png", "fix b.png")).toBe(false);
  // As a guest's window gets it: only the text, and its own pictures are named in its own way.
  for (const [got, whole] of [["look", "look\n\nguest-picture:ab12"], ["Look at this picture.", "guest-picture:ab12\nguest-picture:cd34"], ["word ".repeat(1600).trim(), "word ".repeat(3000)]] as const) expect(isMine(b(got), whole, s)).toBe(true);
});

test("a rename takes along what is on its way", async () => {
  setDraft("old", "first");
  let fail: (e: Error) => void = () => {};
  const was = bridge.send;
  bridge.send = () => new Promise((_, no) => (fail = no));
  const sending = sendDraft("old").catch(() => "failed");
  setDraft("old", "second");
  renamed("old", "new");
  expect([draft("old"), draft("new")]).toEqual(["", "second"]);
  fail(new Error("no line"));
  expect(await sending).toBe("failed");
  bridge.send = was;
  expect([draft("old"), draft("new")]).toEqual(["", "first\nsecond"]);
});
