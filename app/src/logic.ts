import { lively } from "./verbs";
import { t as words } from "./words";
import type { ChatEvent, FileKind, Item, Output, Row, ToolItem, Talk } from "./types";

/** A chat as it is drawn: tool calls in a row fold into one line. */
export type Block = { kind: "item"; item: Exclude<Item, ToolItem>; key: string } | { kind: "tools"; tools: ToolItem[]; key: string };

export function blocks(items: Item[]): Block[] {
  const out: Block[] = [];
  items.forEach((item, i) => {
    const last = out[out.length - 1];
    // Asked beside other tools it waits for them, and is asked again: the first never gets an answer.
    if (item.kind === "advice" && !item.until_ms && items.slice(i + 1).some((x) => x.kind !== "you")) return;
    if (item.kind !== "tool") out.push({ kind: "item", item, key: `i${i}` });
    else if (last?.kind === "tools") last.tools.push(item);
    else out.push({ kind: "tools", tools: [item], key: `t${i}` });
  });
  return out;
}

/** "Ran 3 commands, edited 2 files" */
export function toolsLine(tools: ToolItem[]): string {
  if (tools.length === 1) return words.didWhat(...toolWords(tools[0]!));
  const n = { bash: 0, edit: 0, read: 0, look: 0, search: 0, agent: 0, other: 0 };
  const files = new Set<string>();
  for (const t of tools) {
    const g = group(t.name);
    if (g === "edit") files.add(t.summary);
    n[looks(t) ? "look" : g]++;
  }
  return words.didAll({ ...n, edit: files.size });
}

/** It opened a picture: that is looking, not reading. */
const looks = (t: ToolItem) => group(t.name) === "read" && t.files.length > 0 && t.files.every((f) => fileKind(f) === "image" && !/\.svg$/i.test(f));

export function group(name: string): "bash" | "edit" | "read" | "search" | "agent" | "other" {
  if (name === "Bash" || name === "PowerShell") return "bash";
  if (["Edit", "Write", "MultiEdit", "NotebookEdit"].includes(name)) return "edit";
  if (name === "Read") return "read";
  if (["Grep", "Glob", "WebSearch", "WebFetch", "ToolSearch"].includes(name)) return "search";
  if (name === "Agent" || name === "Task") return "agent";
  return "other";
}

export function toolVerb(name: string): string {
  switch (group(name)) {
    case "bash": return words.did.bash;
    case "edit": return name === "Write" ? words.did.write : words.did.edit;
    case "read": return words.did.read;
    case "search": return words.did.search;
    case "agent": return words.did.agent;
    default: return name.startsWith("mcp__") ? name.split("__").pop()! : name;
  }
}

/** What it did and to what. A command with a description says it itself: "Run the tests". */
export function toolWords(t: ToolItem): [verb: string, what: string] {
  const what = stripVerb(t.summary);
  const command = what !== t.summary || !what || t.detail.text.includes(what.replace(/…$/, ""));
  return group(t.name) === "bash" && !command ? ["", what] : [looks(t) ? words.did.look : toolVerb(t.name), what];
}

/** What a command is about: without the folder it goes to first, and what it sets up. */
export function bareCommand(s: string): string {
  const line = s.split("\n").find((l) => l.trim() && !l.trim().startsWith("#"))?.trim() ?? "";
  let now = line;
  for (let was = ""; was !== now; ) was = now, now = now.replace(/^(?:(?:cd|pushd|export|set|source|\.)\s[^;&|"'$()]*|\w+=[^\s;&|"'$()]*)\s*(?:&&|;)\s*/, "");
  return now || line;
}

/** The Rust side describes a running call ("Running cargo test"); here it is past. */
export function stripVerb(s: string): string {
  return s.replace(/^(Running|Editing|Writing|Reading|Searching for|Searching|Fetching|Agent:|Looking for|Looking at)\s+/, "");
}

/** Put an update into the items shown (it replaces everything from `from` on). */
export function applyUpdate(items: Item[], u: NonNullable<ChatEvent["update"]>): Item[] {
  return [...items.slice(0, u.from), ...u.items];
}

export function since(ms: number | null, now: number): string {
  if (!ms) return "";
  const s = Math.max(0, Math.floor((now - ms) / 1000));
  const { ago } = words;
  if (s < 60) return ago.s(s);
  if (s < 3600) return ago.m(Math.floor(s / 60));
  return s < 86400 ? ago.h(Math.floor(s / 3600)) : ago.d(Math.floor(s / 86400));
}

/** By day, and in each what one session wrote in a row without a break of five minutes. */
export function grouped(all: Talk[]): { day: string; at: number; runs: { from: string; to: string; at: number; all: Talk[] }[] }[] {
  const days: ReturnType<typeof grouped> = [];
  for (const m of all) {
    const day = new Date(m.at).toDateString();
    let d = days.at(-1);
    if (d?.day !== day) days.push((d = { day, at: m.at, runs: [] }));
    const r = d.runs.at(-1);
    if (r?.from === m.from && r.to === m.to && !m.you && m.at - r.all.at(-1)!.at < 5 * MIN) r.all.push(m);
    else d.runs.push({ from: m.from, to: m.to, at: m.at, all: [m] });
  }
  return days;
}

/** The sessions you can write to in the group chat. */
export const inGroup = (rows: Row[]) => rows.filter((r) => r.status !== "exited" && r.agent !== "other");

/** The "@foot" that ends at the cursor; only "@" is one too. Not in an address. */
export function atName(text: string, cursor: number): { start: number; query: string } | null {
  const m = /(?:^|[\s(])(@([\p{L}\p{N}_.-]*))$/u.exec(text.slice(0, cursor));
  return m && { start: cursor - m[1]!.length, query: m[2]!.toLowerCase() };
}

export function initials(name: string): string {
  const w = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  const two = w.length > 1 ? w[0]![0]! + w[1]![0]! : (w[0] ?? name).slice(0, 2);
  return two.toUpperCase();
}

export const shortPath = (p: string) => p.replace(/^\/home\/[^/]+/, "~");

const MIN = 60_000;
/** It works, but nothing has come from it for longer than is usual: "step" while it thinks, "tool" while one runs. In 82,000 waits of
 *  real sessions a half per cent of the first were over 4 minutes, and 15 of 26,000 tools over 10. Only for Claude, whose hooks tell
 *  of every step; what its subagents do doesn't reach this clock, so not while some run. */
export function quiet(r: Row, now: number): "step" | "tool" | null {
  if (r.status !== "working" || r.agent !== "claude" || !r.since_ms || !r.activity) return null;
  if (r.work.helpers.some((h) => h.ended === null) || r.work.flows.some((f) => f.ended === null)) return null;
  const thinks = /^Thinking\b/.test(r.activity), gone = now - r.since_ms;
  return thinks ? (gone > 4 * MIN ? "step" : null) : gone > 10 * MIN ? "tool" : null;
}

/** It waits for you: a menu on its screen, or a question at the end of what it said. */
/** A choice of Claude's that is a field for your own words (`own_words` in chat.rs). */
export const ownWords = (label: string): boolean => /^(\[ \] )?(Type something|Tell Claude what)/.test(label);

export const needs = (r: Pick<Row, "status" | "asks">): boolean => r.status === "waiting" || !!r.asks;
/** How it stands, for the eye. */
export const seen = (r: Row): Row["status"] => (needs(r) ? "waiting" : r.status);
/** Claude itself does nothing: it waits for what it has sent out. How many those are; 0 when it works itself. */
export function waitsFor(r: Row): number {
  if (r.status !== "working" || !/^(Agent|Task|TaskOutput|Workflow)$/.test(r.tool ?? "")) return 0;
  return r.work.helpers.filter((h) => h.ended === null).length + r.work.flows.filter((f) => f.ended === null).length;
}

export function statusLine(r: Row): string {
  if (r.asks) return r.note || words.needsYou;
  if (r.status === "waiting") return r.activity || words.needsYou;
  if (r.status === "exited") return words.exited;
  if (r.failed && r.status === "idle") return words.errored(r.note);
  const still = quiet(r, Date.now());
  if (still) return still === "step" ? words.quiet : words.stillAt(r.activity);
  // Its own words say more than the command that runs right now: that one is in the chat.
  if (r.doing) return r.doing;
  const others = waitsFor(r);
  if (others) return words.waitsFor(others);
  if (r.status === "working") return lively(r.activity, r.name, r.since_ms, Date.now());
  // Its heading already says it is ready: its folder says more, unless it has the same name.
  const at = shortPath(r.cwd);
  return r.note || (at === "~" ? words.home : baseName(at) === r.name ? "" : at);
}

/** The key as on a Latin keyboard: with an Arabic layout Ctrl+K types "ن", and is still Ctrl+K. ٣ is 3. */
export function pressed(e: { key: string; code: string }): string {
  if (e.code === "Backquote") return "`";
  if (e.code === "Period" && /[^\x00-\x7f]/.test(e.key)) return "."; // "ز" there
  if (e.code === "Comma" && /[^\x00-\x7f]/.test(e.key)) return ","; // "و" there
  if (/^[٠-٩۰-۹]$/.test(e.key)) return String(e.key.charCodeAt(0) & 15);
  return /^Key[A-Z]$/.test(e.code) && !/^[a-z]$/i.test(e.key) ? e.code[3]!.toLowerCase() : e.key;
}

export const baseName = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path;

export function fileKind(path: string): FileKind {
  const ext = baseName(path).split(".").pop()!.toLowerCase();
  if (["html", "htm"].includes(ext)) return "page";
  if (["md", "markdown"].includes(ext)) return "markdown";
  if (["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "svg"].includes(ext)) return "image";
  return ext === "pdf" ? "pdf" : "text";
}

/** What one tool call leaves to look at: published or sent things, pages and pictures it wrote. */
export function madeBy(t: ToolItem): Output[] {
  if (!t.result || t.result.error) return [];
  if (t.made) {
    const one = t.files.length === 1;
    return t.files.map((path) => ({ path, title: (one && t.made!.title) || baseName(path), url: t.made!.url, made: true }));
  }
  if (t.name !== "Write") return [];
  return t.files.filter((f) => ["page", "image"].includes(fileKind(f))).map((path) => ({ path, title: baseName(path), url: null, made: false }));
}

/** The cards under a row of tool calls: each thing once, the last way it was made. */
export function cards(tools: ToolItem[]): Output[] {
  const by = new Map<string, Output>();
  for (const o of tools.flatMap(madeBy)) {
    const old = by.get(o.path);
    by.delete(o.path);
    by.set(o.path, old && !o.made ? old : { ...o, title: o.title === baseName(o.path) && old ? old.title : o.title, url: o.url ?? old?.url ?? null });
  }
  return [...by.values()];
}

/** Everything in the conversation that can be shown beside it, newest first: made things, then changed files. */
export function outputs(items: Item[]): { made: Output[]; files: Output[] } {
  const tools = items.filter((i): i is ToolItem => i.kind === "tool");
  const made = cards(tools).reverse();
  const seen = new Set(made.map((m) => m.path));
  const files: Output[] = [];
  for (const t of tools.toReversed()) {
    if (group(t.name) !== "edit" || t.result?.error) continue;
    for (const path of t.files) {
      if (seen.has(path)) continue;
      seen.add(path);
      files.push({ path, title: baseName(path), url: null, made: false });
    }
  }
  return { made, files };
}

/** `code` in a reply that names a file: `src/x.rs:12`, or one this conversation touched. */
export function looksLikeFile(code: string, known: ReadonlySet<string>): boolean {
  if (code.length > 200 || /\s/.test(code) || /^[a-z]+:\/\//i.test(code)) return false;
  const bare = code.replace(/(:\d+){1,2}$/, "");
  if (known.has(baseName(bare)) && bare.endsWith(baseName(bare))) return /\.\w+$/.test(bare);
  return /^(~?\/|\.{1,2}\/|[\w.@-]+\/)([\w.@-]+\/)*[\w.@-]*\.[a-z]\w{0,9}$/i.test(bare);
}

/** The font size, up to 14, at which the widest line fits into `width` (0.6 = the width of a letter in JetBrains Mono). */
export function fitFont(text: string, width: number): number {
  const cols = Math.max(40, ...text.split("\n").map((l) => [...l].length));
  return Math.max(9, Math.min(14, Math.floor((width / cols / 0.6) * 20) / 20));
}

/** A long document in parts that start at a heading or paragraph: laying out one
 *  long text takes far longer than its parts. Code blocks stay whole. */
export function parts(text: string, size = 8000): string[] {
  const out: string[] = [];
  let part = "";
  let fence = "";
  let blank = true;
  for (const line of text.split("\n")) {
    const f = /^ {0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    if (!fence && blank && part.length >= size && /^\S/.test(line) && !/^([-*+>|]|\d+[.)])/.test(line)) {
      out.push(part);
      part = "";
    }
    if (f && !fence) fence = f;
    else if (f && f.startsWith(fence) && line.trim() === f) fence = "";
    part += line + "\n";
    blank = !line.trim();
  }
  out.push(part);
  return out;
}

/** Claude's question: what it asks, what kind of thing it is about ("Bash command") and that thing itself.
 *  The terminal begins with the kind, on a line of its own, and ends with the question. */
export function asked(text: string): { title: string; kind: string; about: string } {
  const lines = text.trim().split("\n");
  const last = lines.at(-1)!.trim();
  if (!/[?؟]$/.test(last) || last.length > 160) return { title: "", kind: "", about: text.trim() };
  const about = lines.slice(0, -1).join("\n").trim();
  const [, kind = "", rest = about] = /^(.{1,60})\n\s*\n([^]+)$/.exec(about) ?? [];
  return { title: last, kind: kind.trim(), about: rest };
}

/** "claude-opus-5-5" as people say it: "Opus 5.5". One it doesn't know stays as it is. */
export function modelName(id: string): string {
  // agy's: "gemini-4-neon-high" is Gemini 4 Neon (the effort is not part of the name).
  const [, version, kind] = /^gemini-(\d+(?:\.\d+)?)-([a-z]+)/.exec(id) ?? [];
  if (version && kind) return `Gemini ${version} ${kind[0]!.toUpperCase()}${kind.slice(1)}`;
  // Codex's: "gpt-6.1-sol".
  const [, gpt, line = ""] = /^gpt-(\d+(?:\.\d+)?)((?:-[a-z]+)*)$/.exec(id) ?? [];
  if (gpt) return `GPT-${gpt}${line.split("-").map((w) => w && ` ${w[0]!.toUpperCase()}${w.slice(1)}`).join("")}`;
  const [, name, major, minor] = /^claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{8})?(?:\[.*\])?$/.exec(id) ?? [];
  return name ? `${name[0]!.toUpperCase()}${name.slice(1)} ${[major, minor].filter(Boolean).join(".")}` : id;
}

/** The command a question is about, exactly as it will run, and what the terminal says about it besides. It comes from
 *  the chat: the terminal breaks long lines and puts its own words behind the command, so what it shows can't be copied.
 *  Nothing, unless both are the same command. */
export function commandIn(about: string, items: Item[]): { command: string; rest: string } | undefined {
  const bare = (s: string) => s.replace(/\s+/g, "");
  const shown = bare(about);
  let best: { command: string; rest: string } | undefined;
  for (const x of items) {
    if (x.kind !== "tool" || x.result || x.detail.cut || !/^(Bash|PowerShell)$/.test(x.name)) continue;
    const command = x.detail.text.trim(), long = bare(command).length;
    if (!long || !shown.startsWith(bare(command)) || (best && bare(best.command).length >= long)) continue;
    let at = 0;
    for (let n = 0; n < long; at++) if (/\S/.test(about[at]!)) n++;
    // It ends where a line ends, or it is only the beginning of another one.
    if (/^[^\S\n]*(\n|$)/.test(about.slice(at))) best = { command, rest: about.slice(at).trim() };
  }
  return best;
}

export interface Line { sign: "+" | "-" | " "; text: string }
/** An edit as the lines it changed. It comes as all the old lines, then all the new ones; what both begin and end with
 *  did not change. Of a text that was cut the end is not known. */
export function changed(text: string, cut: boolean): Line[] {
  const all = text.replace(/\n$/, "").split("\n");
  if (!/^[-+]/.test(text) || all.some((l) => !/^[-+]/.test(l))) return [];
  const of = (sign: string) => all.filter((l) => l[0] === sign).map((l) => l.slice(1));
  const [old, now] = [of("-"), of("+")];
  const most = Math.min(old.length, now.length);
  let head = 0;
  while (head < most && old[head] === now[head]) head++;
  let tail = 0;
  while (!cut && tail < most - head && old.at(-1 - tail) === now.at(-1 - tail)) tail++;
  const as = (sign: Line["sign"]) => (t: string): Line => ({ sign, text: t });
  return [...old.slice(0, head).map(as(" ")), ...old.slice(head, old.length - tail).map(as("-")), ...now.slice(head, now.length - tail).map(as("+")), ...old.slice(old.length - tail).map(as(" "))];
}

/** The part of a line that is another one now, when a line was changed and not replaced: at least a fifth of both is as it was. */
export function middle(old: string, now: string): { old: [number, number]; now: [number, number] } | null {
  const most = Math.min(old.length, now.length), long = Math.max(old.length, now.length);
  if (long >= 500 || old === now) return null;
  let head = 0;
  while (head < most && old[head] === now[head]) head++;
  let tail = 0;
  while (tail < most - head && old.at(-1 - tail) === now.at(-1 - tail)) tail++;
  const same = old.slice(0, head).trim().length + old.slice(old.length - tail).trim().length;
  return same * 5 < Math.max(old.trim().length, now.trim().length) ? null : { old: [head, old.length - tail], now: [head, now.length - tail] };
}
/** For each line which part of it changed: as many lines out as came in stand for each other, one by one. */
export function middles(lines: Line[]): ([number, number] | undefined)[] {
  const out: ([number, number] | undefined)[] = lines.map(() => undefined);
  for (let i = 0; i < lines.length; ) {
    const run = (sign: string, from: number) => { let n = from; while (lines[n]?.sign === sign) n++; return n - from; };
    const del = run("-", i), add = run("+", i + del);
    if (del && del === add) for (let k = i; k < i + del; k++) {
      const m = middle(lines[k]!.text, lines[k + del]!.text);
      if (m) (out[k] = m.old), (out[k + del] = m.now);
    }
    i += del + add || 1;
  }
  return out;
}

/** What came after your own last message: not a guest's, nor another agent's. */
export const sinceYours = (items: Item[]): Item[] => items.slice(items.findLastIndex((i) => i.kind === "you" && !i.from) + 1);

/** How many lines a step added and took away in its file. An older service sends only what is shown, which can be cut. */
export function counted(tool: ToolItem): [add: number, del: number] {
  if (tool.lines) return tool.lines;
  const lines = group(tool.name) === "edit" ? changed(tool.detail.text, tool.detail.cut) : [];
  return [lines.filter((l) => l.sign === "+").length, lines.filter((l) => l.sign === "-").length];
}

/** The model that answers now took the place of this one, because that one refused. */
export function loweredFrom(items: Item[], now: string | null | undefined): string | null {
  const last = items.findLast((i) => i.kind === "note" && !!i.model);
  return last?.kind === "note" && last.model?.lowered && last.model.to === now ? last.model.from : null;
}

/** 950, 3.4k, 128k */
export const short = (n: number): string => (n < 1000 ? `${n}` : n < 99_950 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : n < 999_500 ? `${Math.round(n / 1000)}k` : `${(n / 1e6).toFixed(1)}M`);

export interface Change { path: string; edits: { lines: Line[]; cut: boolean }[]; add: number; del: number }
/** What was changed in each file of this conversation; the file changed last comes first. */
export function changes(items: Item[]): Change[] {
  const by = new Map<string, Change>();
  for (const t of items) {
    if (t.kind !== "tool" || group(t.name) !== "edit" || !t.result || t.result.error) continue;
    const lines = changed(t.detail.text, t.detail.cut);
    for (const path of t.files) {
      const [add, del] = counted(t);
      const c = by.get(path) ?? { path, edits: [], add: 0, del: 0 };
      by.delete(path);
      by.set(path, c);
      c.edits.push({ lines, cut: t.detail.cut });
      (c.add += add), (c.del += del);
    }
  }
  return [...by.values()].reverse();
}

/** As people type it in a search: no marks over the letters, and the Arabic letters that are often swapped are one. */
const plain = (s: string) => s.normalize("NFKD").replace(/[\p{M}\u200e-\u200f\u2066-\u2069]/gu, "").replace(/ى/g, "ي").replace(/ة/g, "ه").toLowerCase();

/** Where `typed` is in `text`, by the same letters as in every other search. */
export function places(text: string, typed: string): [number, number][] {
  const look = plain(typed.trim());
  if (!look || !plain(text).includes(look)) return [];
  let all = "";
  const from: number[] = [];
  let at = 0;
  for (const c of text) {
    const p = plain(c);
    for (let i = 0; i < p.length; i++) from.push(at);
    all += p;
    at += c.length;
  }
  from.push(at);
  const out: [number, number][] = [];
  for (let i = all.indexOf(look); i >= 0; i = all.indexOf(look, i + look.length)) out.push([from[i]!, from[i + look.length]!]);
  return out;
}
/** What of a message can be read on the page, near enough to count in: without the signs of Markdown and the addresses of links. */
export const readable = (md: string): string => md.replace(/\]\([^)\n]*\)/g, "").replace(/^ *```.*$/gm, "").replace(/\*\*|`|^#+ /gm, "");

/** Does what was typed find this? Each word has to be in it as it is: 1 at the start of its name, less anywhere else. */
export function found(typed: string, [name = "", ...more]: string[]): number {
  const looked = plain(typed).split(/\s+/).filter(Boolean);
  const all = plain([name, ...more].join("\n"));
  if (!looked.every((w) => all.includes(w))) return 0;
  return plain(name).startsWith(looked[0] ?? "") ? 1 : 0.5;
}

/** A path from the Windows side as Claude (in WSL) sees it: `C:\\Users\\a\\x.png` → `/mnt/c/Users/a/x.png`,
 *  `\\\\wsl.localhost\\arch\\home\\a` → `/home/a`. */
export function windowsToWsl(p: string): string {
  const drive = /^([A-Za-z]):[\\/]?(.*)$/.exec(p);
  if (drive) return `/mnt/${drive[1]!.toLowerCase()}/${drive[2]!.replaceAll("\\", "/")}`.replace(/\/$/, "") || "/";
  const wsl = /^\\\\wsl(?:\.localhost|\$)\\[^\\]+(.*)$/i.exec(p);
  if (wsl) return wsl[1]!.replaceAll("\\", "/") || "/";
  return p.replaceAll("\\", "/");
}

/** What a notification says: one line, without marks, not all of a long one (as in Lanner). */
export const noteText = (r: Row, kind: "needs" | "stopped" | "finished") => [...unmarked(kind === "needs" ? statusLine(r) : r.note.replaceAll("_", " ")).replace(/\s+/g, " ").trim()].slice(0, 200).join("");

/** Markdown in one line of a list: its words, without the marks around them. What stands in `code` keeps its own. */
export const unmarked = (text: string) => text.split(/(`[^`\n]+`)/).map((p, i) => (i % 2 ? p.slice(1, -1) : p.replace(/(\*\*|~~)(?=\S)([^\n]*?\S)\1/g, "$2").replace(/^(?:#{1,6}|>) /gm, ""))).join("");
