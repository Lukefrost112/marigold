import { HelpCircleIcon, BubbleChatIcon, UserMultiple02Icon, LinkSquare02Icon, Add01Icon, AiBrain01Icon, FolderAddIcon, Mic01Icon, PinIcon, PinOffIcon, Settings02Icon, SmileIcon, StopIcon, SparklesIcon, ComputerTerminal01Icon, DashboardSquare02Icon, Files01Icon, Search01Icon, SidebarLeftIcon, WorkHistoryIcon } from "@hugeicons/core-free-icons";
import type { IconSvgElement } from "@hugeicons/react";
import { Command } from "cmdk";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Group, Panel, Separator, useDefaultLayout } from "react-resizable-panels";
import { bridge } from "./bridge";
import { began, came, ended, leave, slow, useGoing } from "./commands";
import { MenuCard } from "./menu";
import { Ask, Conversation, Problem, Queue } from "./chat";
import { Composer } from "./composer";
import { applyUpdate, baseName, changes as allChanges, fileKind, found, loweredFrom, madeBy, modelName, noteText, outputs, pressed, shortPath, sinceYours, statusLine, inGroup, quiet } from "./logic";
import { ordered, sections, step } from "./arrange";
import { Arrange, Face, Mixed, mixed, ProjectDialog } from "./projects";
import { onward, settle } from "./focus";
import { Leaving, Opens, Presence, settling, useCalm, useKeyHints, useLast, useLasting, useMovesOver } from "./motion";
import { t } from "./words";
import { CopyButton, Open } from "./markdown";
import { arrived, draft, stillOnWay, movePics, sendCommand, setDraft, useOnWay } from "./drafts";
import { FILE_ICON, Side, type View } from "./side";
import { Edge, useListWidth } from "./edge";
import { Sidebar } from "./sidebar";
import { Start } from "./start";
import { NoSessions, OldService, OpenAgain, SetUp, useSetup } from "./first";
import { stopEverybody } from "./group";
import { Talks, TalksRow, useTalks } from "./talks";
import { follow, play } from "./sounds";
import { prefsNow, Settings, useUpdates, type SettingsPage } from "./settings";
import { acts as actsOf, MoreMenu, useSessionActions } from "./actions";
import { Details } from "./agent";
import { RunThere } from "./share";
import { TerminalPanel, type TermTab } from "./terminal";
import { done, isVoiceBox, putBefore, setVoiceNames, talk, useStoppedWords, useVoiceLevel, voice } from "./voice";
import { Overview, Strip } from "./work";
import type { Act } from "./actions";
import type { Change, ChatEvent, Found, Item, Mode, OpenMenu, Output, Project, Question, Row, Sessions, Stamp, Which } from "./types";
import { IconButton, Boundary, Button, Dots, Icon, State, Tip } from "./ui";

interface Chat { session: string; missing: boolean; items: Item[]; earlier: boolean; queue: string[]; wordless: number; tokens: number; model: string | null; stamp: Stamp | null; /** From this one of `items` on it came while you were in another session. */ news?: number }

function useNow(): number {
  const [now, set] = useState(Date.now);
  useEffect(() => {
    const t = setInterval(() => set(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  return now;
}

export function useSessions(): Sessions | null {
  const [data, set] = useState<Sessions | null>(null);
  useEffect(() => {
    const off = bridge.onSessions(set);
    void bridge.sessions().then((s) => s && set((old) => old ?? s));
    return off;
  }, []);
  return data;
}

function useStored(key: string, first: boolean): [boolean, (f: (on: boolean) => boolean) => void] {
  const [on, set] = useState(() => (localStorage.getItem(key) ?? (first ? "1" : "0")) === "1");
  useEffect(() => localStorage.setItem(key, on ? "1" : "0"), [key, on]);
  return [on, set];
}

function useMedia(query: string): boolean {
  const q = useMemo(() => matchMedia(query), [query]);
  const [matches, set] = useState(q.matches);
  useEffect(() => {
    const f = () => set(q.matches);
    f(); // another question, another answer
    q.addEventListener("change", f);
    return () => q.removeEventListener("change", f);
  }, [q]);
  return matches;
}

/** Below this the side panel covers the chat instead of squeezing it. */
const ROOM = 800;
/** The open sidebar leaves less than that (its width, and the ground around the panes). */
const tightAt = (list: number) => `(max-width: ${ROOM + list + 35}px)`;
/** From this width on the overview stands beside the chat, when nothing else does: its column, and room left and right of the text. */
const WIDE = 1040;

export function App() {
  useUpdates();
  const data = useSessions();
  useEffect(() => setVoiceNames([...(data?.rows ?? []).map((r) => r.name), ...(data?.projects ?? []).map((p) => p.name)]), [data]);
  const setup = useSetup();
  const looksAt = useRef<string | null>(null);
  const listen = useRef(follow((s) => void play(s), (name) => document.hasFocus() && looksAt.current === name, (r, kind) => {
    // As long as Marigold is in front, its list says it.
    const p = prefsNow();
    if (p.notify && !document.hasFocus() && (kind !== "finished" || p.notifyDone)) void bridge.notify({ name: r.name, kind, text: p.notifyText ? noteText(r, kind) : "" }).catch(() => {});
  }));
  useEffect(() => listen.current(data), [data]);
  const now = useNow();
  const [selected, setSelected] = useState<string | null>(() => localStorage.getItem("selected"));
  const [shownChat, setChat] = useState<Chat | null>(null);
  /** The chats you looked at, by session: going back to one shows it at once, and what is new since then comes after it. */
  const kept = useRef(new Map<string, Chat>());
  const [question, setQuestion] = useState<Question | null>(null);
  const [menu, setMenu] = useState<OpenMenu | null>(null);
  const [error, setError] = useState<string | null>(null);
  const talked = useTalks();
  const [between, setBetween] = useState(false);
  const [wideFolded, setWideFolded] = useStored("folded", false);
  const [side, setSide] = useState<View | null>(null);
  // Too narrow for an open sidebar: it stays folded, and folds again after a choice.
  const small = useMedia("(max-width: 759px)");
  const [listWidth, setListWidth] = useListWidth();
  const tight = useMedia(tightAt(listWidth ?? 264));
  // Beside the chat there is one thing: what Claude made, or a terminal.
  const [terminal, setTerminal] = useStored("terminal", false);
  const term = useRef(terminal);
  term.current = terminal;
  const narrow = small || (tight && (side !== null || terminal));
  const main = useRef<HTMLElement>(null);
  const [peek, setPeek] = useState(false);
  const folded = narrow ? !peek : wideFolded;
  const fold = useCallback(() => (narrow ? setPeek((p) => !p) : setWideFolded((f) => !f)), [narrow, setWideFolded]);
  const [palette, setPalette] = useState(false);
  const [starting, setStarting] = useState<"new" | "resume" | null>(null);
  const [settings, setSettings] = useState<SettingsPage | null>(null);
  // A subagent, workflow or command, open over the chat; `from`: the workflow it was opened from.
  const [agentView, setAgentView] = useState<{ session: string; which: Which; from?: Which } | null>(null);
  const [overview, setOverview] = useStored("overview", true);
  const [jump, setJump] = useState<{ item: number } | null>(null);
  useVoiceLevel();
  // The project a new session is started from ("New session here").
  const [startIn, setStartIn] = useState<Project | null>(null);
  const startWith = useCallback((how: "new" | "resume", project: Project | null = null) => (setPalette(false), setStartIn(project), setStarting(how)), []);
  const [editing, setEditing] = useState<Project | "new" | null>(null);
  /** What had the focus before the palette, or before the side panel. */
  const before = useRef<Element | null>(null);
  const opener = useRef<Element | null>(null);
  const choose = useCallback((name: string) => {
    onward();
    settling();
    // Asked for in the last session's folder, and not used: it doesn't count in this one's.
    grab.current = false;
    setSelected(name);
    setBetween(false);
    setPeek(false);
    if (main.current!.clientWidth < ROOM) setTerminal(() => false); // it would cover what you chose
    before.current = null; // on to its message box
    settle();
  }, [setTerminal]);
  // Clicked again and again: its key, for a moment, where its time stands.
  const hints = useKeyHints();
  const [hint, setHint] = useState<{ name: string; key: string } | null>(null);
  useEffect(() => {
    if (!hint) return;
    const gone = setTimeout(() => setHint(null), 6000);
    return () => clearTimeout(gone);
  }, [hint]);
  const search = useCallback(() => {
    before.current = document.activeElement;
    setPalette(true);
  }, []);
  useEffect(() => (palette ? () => settle(before.current) : undefined), [palette]);
  const backTo = useRef<typeof agentView>(null);
  const show = useCallback((o: View) => {
    backTo.current = null;
    opener.current = document.activeElement;
    setSide(o);
    setBetween(false);
    setTerminal(() => false);
  }, [setTerminal]);
  const hideSide = useCallback(() => {
    setSide(null);
    if (backTo.current) setAgentView(backTo.current);
    else settle(opener.current);
    backTo.current = null;
  }, []);
  const [tab, setTab] = useState<TermTab>("mine");
  // The shell takes the keyboard only when you ask for it. Changing the session must
  // not: the next thing typed is meant for Claude, and Enter would run it.
  const grab = useRef(false);
  const toggleTerminal = useCallback(() => {
    grab.current = !terminal;
    setTerminal((on) => !on);
    setSide(null);
    if (terminal) settle();
  }, [terminal, setTerminal]);
  const pickTab = useCallback((to: TermTab, focus: boolean) => {
    grab.current = focus && to !== "claude";
    setTab(to);
  }, []);
  const [room, setRoom] = useState(true);
  const pane = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(false);
  const generation = useRef(0);
  const early = useRef<ChatEvent[]>([]);

  const rows = useMemo(() => ordered(data?.rows ?? [], data?.projects), [data]);
  const arrange = useCallback((c: Change | null) => void (c && bridge.arrange(c).catch((e) => setError(String(e)))), []);
  const arranging = useMemo(() => ({ sections: sections(data?.rows ?? [], data?.projects), projects: data?.projects ?? [], arrange }), [data, arrange]);
  const row = rows.find((r) => r.name === selected) ?? null;
  // After a rename or a start the list shows the name only at its next update: until then the session isn't "gone".
  const renamedTo = useRef<string | null>(null);
  const openNew = (name: string) => {
    renamedTo.current = name;
    choose(name);
    // If it never shows up, "gone" may show again after a while (it must not stay hidden for good).
    window.setTimeout(() => renamedTo.current === name && (renamedTo.current = null), 10_000);
  };
  const acts = useSessionActions((from, to) => {
    if (draft(from)) (setDraft(to, draft(from)), setDraft(from, ""));
    movePics(from, to);
    openNew(to);
  }, setError, openNew);
  // A drawer whose session left the list closes for good (it must not come back by itself if the name returns).
  useEffect(() => {
    // Not on a keeper error: the list is an old one then, or empty.
    if (agentView && data && !data.error && !data.rows.some((r) => r.name === agentView.session)) setAgentView(null);
  }, [agentView, data]);
  const locked = data?.can_type === false;
  // One missed answer is no news.
  const unanswered = useLasting(!!data?.error, 1500, "");

  useLayoutEffect(() => {
    const look = (width: number) => (setRoom(width >= ROOM), setWide(width >= WIDE));
    look(main.current!.clientWidth);
    const o = new ResizeObserver(([e]) => look(e!.contentRect.width));
    o.observe(main.current!);
    return () => o.disconnect();
  }, []);
  // Closed somewhere else: the card says it itself, and how.
  const opened = useRef(false);
  const turn = useCallback((m: OpenMenu | null) => {
    if (!m && opened.current && watching.current) ended(watching.current, "closed");
    opened.current = !!m;
    setMenu(m);
  }, []);

  const [modes, setModes] = useState<Record<string, Mode>>({});
  const watching = useRef<string | undefined>(undefined);
  const [lost, setLost] = useState(0);
  const take = useCallback((e: ChatEvent) => {
    const old = kept.current.get(e.session), had = old?.items ?? [], from = e.update?.from ?? 0;
    // A part of something this window has not got: ask for all of it.
    if (from > had.length) return kept.current.delete(e.session), void (e.session === watching.current && setLost((n) => n + 1));
    // What came while you were in another session begins here.
    const grew = e.update ? from + e.update.items.length > had.length : false;
    const news = e.first ? (had.length && grew ? had.length : undefined) : old?.news;
    const now: Chat = e.missing || !e.update
      ? { session: e.session, missing: e.missing, items: [], earlier: false, queue: [], wordless: 0, model: null, tokens: 0, stamp: null }
      : { session: e.session, missing: false, items: e.update.items.length || from < had.length ? applyUpdate(had, e.update) : had, earlier: e.update.earlier, queue: e.update.queue ?? [], wordless: e.update.wordless ?? 0, tokens: e.update.tokens ?? 0, model: e.update.model ?? old?.model ?? null, stamp: e.stamp ?? old?.stamp ?? null, news };
    kept.current.delete(e.session); // the last one looked at stands last
    kept.current.set(e.session, now);
    if (kept.current.size > 12) kept.current.delete(kept.current.keys().next().value!);
    if (e.session === watching.current) setChat(now);
    // Something new to look at, made while you watch: show it. Not for what was there before, and
    // never in place of a terminal (you may be typing in it) or of code you are reading.
    if (!e.update || e.first || e.update.from === 0) return;
    const fresh = e.update.items.filter((i) => i.kind === "tool").flatMap(madeBy).findLast((o) => o.made);
    if (fresh && !term.current && main.current!.clientWidth >= ROOM) setSide((s) => (s === null || (s !== "changes" && s.made) ? fresh : s));
  }, []);

  const name = row?.name;
  const chat = shownChat?.session === name ? shownChat : (name && kept.current.get(name)) || null;
  useEffect(() => {
    const offChat = bridge.onChat((e) => {
      // The first update can overtake the answer to `select`: keep it until then.
      if (e.generation > generation.current) early.current.push(e);
      else if (e.generation === generation.current) take(e);
    });
    const offMenu = bridge.onMenu((m) => m.session === watching.current && turn(m.menu));
    // Null: its screen doesn't say now (a question stands there), so what was known stays.
    const offMode = bridge.onMode((m) => setModes((all) => (m.mode && all[m.session] !== m.mode ? { ...all, [m.session]: m.mode } : all)));
    const offQuestion = bridge.onQuestion((q) => q.session === watching.current && setQuestion(q.question));
    const offDraft = bridge.onDraft((d) => putBefore(d.session, d.text));
    return () => (offChat(), offMenu(), offMode(), offQuestion(), offDraft());
  }, [take, turn]);
  useStoppedWords();

  const turnTo = useCallback(async (name: string, have: Stamp | null, still: () => boolean) => {
    const g = await bridge.select(name, have);
    if (!still()) return;
    generation.current = g;
    early.current.filter((e) => e.generation === g).forEach(take);
    early.current = early.current.filter((e) => e.generation > g);
  }, [take]);

  // At the start, the first one in the list. Never later: if yours goes away or gets another
  // name while you type, the rest of the sentence must not land in somebody else's box.
  const started = useRef(false);
  useEffect(() => {
    if (row) (started.current = true), row.name === renamedTo.current && (renamedTo.current = null);
    else if (data && !data.error && rows[0] && !started.current) setSelected(rows[0].name);
  }, [data, row, rows]);
  useEffect(() => {
    if (data && !data.error) for (const k of kept.current.keys()) if (!rows.some((r) => r.name === k)) kept.current.delete(k);
  }, [data, rows]);
  const gone = started.current && !row && selected !== null && selected !== renamedTo.current;

  useEffect(() => void (looksAt.current = between ? null : name ?? null), [name, between]);
  useEffect(() => {
    watching.current = name;
    if (!name) return;
    localStorage.setItem("selected", name);
    const had = kept.current.get(name) ?? null;
    setChat(had);
    setQuestion(null);
    setMenu(null);
    opened.current = false;
    setError(null);
    setSide(null);
    setJump(null);
    let live = true;
    void turnTo(name, had?.stamp ?? null, () => live);
    return () => {
      live = false;
      void leave(name);
      // Seen now.
      const c = kept.current.get(name);
      if (c?.news !== undefined) kept.current.set(name, { ...c, news: undefined });
    };
  }, [name, turnTo]);
  useEffect(() => void (lost && watching.current && turnTo(watching.current, null, () => true)), [lost, turnTo]);

  // Answered, or it went away: its buttons had the focus.
  useEffect(() => (question ? () => settle() : undefined), [question]);
  useEffect(() => (menu ? () => settle() : undefined), [!menu]);

  const said = chat?.session === name ? chat?.items : undefined;
  useEffect(() => void (said && name && came(name, said)), [name, said]);
  const ways = useOnWay(name ?? "");
  const onWay = useMemo(() => (said ? stillOnWay(ways, said, chat?.queue ?? []) : ways), [ways, said, chat]);
  // Commands on their way stand at the end of the chat. One sent while Claude works waits in its queue, and is shown there.
  const going = useGoing(name ?? "");
  const busy = row?.status === "working";
  const inQueue = (input: string) => (chat?.queue ?? []).some((q) => q === input || `! ${q}` === input);
  const shown = said ? going.filter((g) => !(g.queued && busy) && !inQueue(g.input)) : [];
  const states = shown.map((g) => (g.end ?? (menu ? "choose" : slow(g, busy) ? "nothing" : undefined)));
  const running = shown.find((_, i) => !states[i])?.at;
  const out = shown.some((g) => g.queued);
  useEffect(() => void (out && name && began(name)), [out, name]);
  const state = shown.map((g, i) => `${g.id}${states[i]}`).join();
  // Each where it was sent: what came after it stands under it.
  const items = useMemo(() => {
    const here = onWay.filter((w) => !(w.queued && busy));
    if (!said || (!shown.length && !here.length)) return said;
    const all = [...said!, ...here.map((w): Item => ({ kind: "you", text: w.text, cut: false, from: null, going: true }))];
    shown.map((g, i) => [g.queued ? all.length : g.length, { kind: "command", input: g.input, output: null, cut: false, going: states[i] } as Item] as const).reverse().forEach(([at, c]) => all.splice(at, 0, c));
    return all;
  }, [said, state, onWay, busy]);
  useEffect(() => void (said && name && arrived(name, said, chat?.queue ?? [])), [name, said, chat, onWay.length && now]);
  // Among what is on its way it stands elsewhere, but it is the same thing.
  const news = chat?.news !== undefined && said ? items!.indexOf(said[chat.news]!) : -1;
  const { made, files } = useMemo(() => outputs(items ?? []), [items]);
  const edits = useMemo(() => (side || (wide && overview) ? allChanges(items ?? []) : []), [items, side, wide, overview]);
  const lately = useMemo(() => (side === "changes" ? allChanges(sinceYours(items ?? [])) : []), [items, side]);
  const cwd = row?.cwd ?? "/";
  const first: View | undefined = made[0] ?? (files.length ? "changes" : undefined);
  const open = useMemo(() => {
    const all = [...made, ...files];
    return {
      known: new Set(all.map((o) => baseName(o.path))),
      file: (path: string) => {
        // A bare name in a reply means the file of that name in this chat.
        const bare = path.replace(/(:\d+){1,2}$/, "");
        const o = all.find((o) => o.path === path) ?? (bare.includes("/") ? undefined : all.find((o) => baseName(o.path) === bare));
        show(o ?? { path, title: baseName(bare), url: null, made: false });
      },
      error: setError,
    };
  }, [made, files, show]);

  const shortcut = useCallback((key: string): boolean => {
    const k = key.toLowerCase();
    const n = Number(k);
    if (k === "j" || k === "`" || k === "i" || k === ".") setBetween(false);
    if (k === "k") palette ? setPalette(false) : search();
    else if (k === ",") (setPalette(false), setSettings("general"));
    else if (k === "b") fold();
    else if (k === "j" || k === "`") toggleTerminal();
    else if (k === "i" && wide) {
      // In place of what is there, if there is something.
      setOverview((on) => !!side || terminal || !on);
      setSide(null);
      setTerminal(() => false);
      settle();
    }
    else if (k === ".") side ? hideSide() : first && show(first);
    else if (n >= 1 && n <= 9 && rows[n - 1]) (hints.fast("go"), setHint(null), choose(rows[n - 1]!.name));
    else return false;
    return true;
  }, [rows, first, fold, toggleTerminal, palette, search, side, hideSide, show, choose, wide, setOverview, terminal, setTerminal, hints]);
  const pickRow = (name: string) => {
    const i = rows.findIndex((r) => r.name === name);
    if (name !== selected && i >= 0 && i < 9 && hints.slow("go")) setHint({ name, key: `Ctrl+${i + 1}` });
    choose(name);
  };
  /** Opens the agent's own menu for it, as if you had typed the command. What you are writing stays. */
  const changeModel = () => {
    setError(null);
    // Only Claude writes a command down in its conversation; from the others it would stand in the chat as on its way for half a minute.
    const sent = row!.agent === "claude" ? sendCommand(row!.name, "/model", row!.status === "working") : bridge.send(row!.name, "/model");
    void sent.catch((e) => setError(String(e)));
  };

  const changeMode = async (to: Mode | null) => {
    setError(null);
    try {
      const now = await bridge.setMode(row!.name, to);
      if (now.found || !to) return;
      // Claude has it only in sessions that were started in it; elsewhere /plan opens a sidebar in the terminal.
      if (to === "plan" && row!.agent === "claude") acts.run("plan", row!);
      else setError(t.modeMissing(row!.name, t.modes[to].name));
    } catch (e) {
      setError(String(e));
    }
  };

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      // The browser's own: reloading would end your terminals.
      const typed = pressed(e);
      // While a dialog is open they rest: a second one would lie over what is half written there, or a session change behind it.
      if (document.querySelector(`:is(.dialog, .drawer${typed.toLowerCase() === "k" || typed === "," || (e.shiftKey && /^[nr]$/i.test(typed)) ? "" : ", .find"})[data-state="open"]`) && (e.key === "F2" || (e.altKey && /^Arrow(Up|Down)$/.test(e.key)) || (e.ctrlKey && !e.altKey && !e.metaKey && (e.shiftKey ? /^[nr]$/i : /^[kjib.,`1-9]$/i).test(typed)))) return e.preventDefault();
      // F2: rename the session you're in (not while typing).
      if (e.key === "F2" && !e.ctrlKey && !e.altKey && row && !(e.target as Element).closest?.("textarea, input, .xterm, [role=dialog]")) return (e.preventDefault(), acts.run("rename", row));
      // Alt+Up, Alt+Down: move the session you're in, as the arrows alone move between them.
      if (e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && row && !(e.target as Element).closest?.(".xterm, [role=dialog], [role=menu]")) {
        e.preventDefault();
        return arrange(step(arranging.sections, row.name, e.key === "ArrowUp" ? -1 : 1));
      }
      // Ctrl+Shift+N: a new session; Ctrl+Shift+R: resume one (not the browser's hard reload).
      if (e.ctrlKey && e.shiftKey && !e.altKey && !e.metaKey && /^[nr]$/i.test(typed) && !(e.target as Element).closest?.(".xterm")) {
        e.preventDefault();
        return startWith(typed.toLowerCase() === "n" ? "new" : "resume");
      }
      if (e.key === "F5" || e.key === "F7" || (e.ctrlKey && !e.altKey && /^[rpgsu]$/i.test(typed) && !(e.target as Element).closest?.(".xterm"))) return e.preventDefault();
      if (!e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
      // In your terminal every key is the shell's, except the one that hides it.
      if (typed !== "`" && (e.target as Element).closest?.(".xterm")) return;
      if (shortcut(typed)) e.preventDefault();
    };
    // The browser's menu (Reload, Save as, …) has no place here; copying and pasting does.
    const menu = (e: MouseEvent) => {
      const at = e.target as Element;
      // A session row has its own menu (actions.tsx).
      if (!at.closest("textarea, input, nav .row, nav .part-head") && !getSelection()?.toString()) e.preventDefault();
    };
    // While a divider is held, a shown page must not catch the pointer (see styles.css).
    const hold = (e: PointerEvent) => void document.documentElement.toggleAttribute("data-dragging", e.type === "pointerdown" && !!(e.target as Element).closest?.(".divider"));
    const off = new AbortController();
    const o = { signal: off.signal, capture: true };
    window.addEventListener("keydown", key, { signal: off.signal });
    window.addEventListener("contextmenu", menu, o);
    // "Esc cancels", wherever you clicked since. The box itself knows more (a held Space), and what is open over the page closes first.
    window.addEventListener("keydown", (e) => {
      const at = e.target as Element;
      if (e.key !== "Escape" || voice().kind !== "listening" || isVoiceBox(at) || at.closest?.(".xterm") || document.querySelector("[role=dialog][data-state=open], [role=menu]")) return;
      e.preventDefault();
      e.stopPropagation();
      void done(false);
    }, o);
    for (const n of ["pointerdown", "pointerup", "pointercancel"] as const) window.addEventListener(n, hold, o);
    return () => off.abort();
  }, [shortcut, startWith, row, acts, arrange, arranging]);

  // Gemini's and ChatGPT's is known from the first answer on; until then its name is the button.
  const model = chat?.model ? modelName(chat.model) : row && row.agent !== "claude" && row.agent !== "other" ? t.agents[row.agent] : "";
  // Its menu opens over the agent's prompt, so there has to be one.
  const canType = !!row && row.agent !== "other" && !locked && row.status === "idle" && !menu;
  const lower = useMemo(() => loweredFrom(items ?? [], chat?.model), [items, chat?.model]);
  useEffect(() => bridge.onGo(choose), [choose]);
  // A file that a subagent names opens where all files do. The drawer would cover it, so that makes room, and comes back when you close the file.
  const openFrom = (a: NonNullable<typeof agentView>) => ({ ...open, file: (path: string) => (setAgentView(null), a.session === row?.name ? (open.file(path), (backTo.current = a)) : void bridge.openOutside(path).catch((e) => setError(String(e)))) });
  const openWork = (which: Which) => setAgentView({ session: row!.name, which });
  const folders = useMemo(() => new Set(rows.map((r) => r.cwd)), [rows]);
  // One of Gemini's menus counts as waiting for its service; here it is the menu that you opened.
  // Gemini's and ChatGPT's question is read from the screen, whatever the service makes of it (that can be from an older version).
  const waiting = !menu && (row?.status === "waiting" || (!!row && row.agent !== "claude" && !!question));
  // Its question comes a moment after the chat.
  const unreadable = useLasting(waiting && !question && !!chat, 800, row?.name);
  // At its prompt it has read everything.
  const queued = chat?.session === name && (waiting || row?.status === "working") ? [...chat!.queue.map((q) => (going.some((g) => g.input === `! ${q}`) ? `! ${q}` : q)), ...onWay.filter((w) => w.queued).map((w) => w.text)] : [];
  const wordless = chat?.session === name && (waiting || row?.status === "working") ? chat!.wordless : 0;
  const sendQueued = queued.length + wordless > 0 && row!.status === "working" && !locked ? () => (setError(null), void bridge.sendNow(row!.name, "").catch((e) => setError(String(e)))) : undefined;
  const beside = row && (terminal
    ? <TerminalPanel row={row} folders={folders} tab={tab} setTab={pickTab} grab={grab} onClose={toggleTerminal} />
    : side && <Side now={side} cwd={cwd} made={made} files={files} changes={edits} lately={lately} onPick={setSide} onClose={hideSide} onKey={shortcut} onError={setError} />);
  const covered = !!beside && !room;
  const showOverview = wide && overview && !beside;
  useMovesOver(pane, `${!!beside && room} ${showOverview}`);
  const settingsPage = useLast(settings, "general"), startTab = useLast(starting, "new");
  const cover = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // What is under it can't be used, so the focus moves onto it.
    if (covered && !document.activeElement?.closest(".xterm, [role=dialog]")) cover.current?.focus({ preventScroll: true }); // it is still outside, on its way in
  }, [covered]);
  // Not for its menu, which is drawn elsewhere in the page and closes itself; and in a terminal it is the shell's.
  const escape = (e: React.KeyboardEvent) => e.key === "Escape" && !terminal && e.currentTarget.contains(e.target as Node) && hideSide();
  const away = () => (terminal ? toggleTerminal() : hideSide());
  const columns = useDefaultLayout({ id: terminal ? "with-terminal" : "with-files", panelIds: !beside || !room ? ["chat"] : ["chat", "side"], onlySaveAfterUserInteractions: true });
  return (
    <Arrange.Provider value={arranging}>
    <Mixed.Provider value={mixed(rows)}>
    <div className="flex h-full flex-col">
      <TitleBar />
      <div className="room">
        <Sidebar talks={(talked.length > 0 || inGroup(rows).length > 1) && <TalksRow last={talked.at(-1)} on={between} folded={folded} now={now} onOpen={() => (setBetween(true), setPeek(false))} />} data={data} selected={between ? null : selected} folded={folded} lost={unanswered} now={now} onSelect={pickRow} hint={hint} onFold={fold} onSearch={search} onNew={() => startWith("new")} onSettings={(p) => setSettings(p ?? "general")} onAct={acts.run} onNewIn={(p) => startWith("new", p)} onProject={setEditing} onAgent={(r, which) => setAgentView({ session: r.name, which })} />
        {!folded && <Edge onWidth={setListWidth} />}
        <Leaving turns of={agentView && rows.some((r) => r.name === agentView.session) ? agentView : null}>{(a, shown) => {
          const of = rows.find((r) => r.name === a.session);
          return of && <Open.Provider value={openFrom(a)}><Details open={shown} session={of} which={a.which} now={now} onOpen={(which) => setAgentView({ session: a.session, which, from: a.which })} onBack={a.from && (() => setAgentView({ session: a.session, which: a.from! }))} onClose={() => setAgentView(null)} /></Open.Provider>;
        }}</Leaving>
        {acts.dialog}
        <Leaving of={editing}>{(p, open) => <ProjectDialog open={open} project={p === "new" ? undefined : p} onClose={() => setEditing(null)} />}</Leaving>
        <Settings open={settings !== null} page={settingsPage} onPage={setSettings} onClose={() => setSettings(null)} />
        <Start rows={rows} open={starting !== null} tab={startTab} onTab={setStarting} folder={startIn?.folder} onClose={() => setStarting(null)} onStarted={(n) => {
          setStarting(null);
          // Its folder puts it there by itself; without one, or from another folder, it is put there.
          if (startIn && !startIn.folder) arrange({ do: "project", name: n, project: startIn.name });
          openNew(n);
        }} />
        <main ref={main} className="relative min-w-0 flex-1">
          {between ? <Talks all={talked} rows={rows} onSession={choose} onClose={() => (setBetween(false), settle())} /> : !row ? (
            <div className="pane h-full">
              {data && (setup && setup.state !== "ready" && (data.error || setup.state === "no-agent" || setup.state === "no-sign-in") ? <SetUp setup={setup} onJoin={() => setSettings("remote")} /> : data.error ? <Empty alert title={t.unreachable} text={t.unreachableText} detail={data.error} /> : !rows.length && data.left?.length ? <OpenAgain left={data.left} /> : gone ? <Gone name={selected} others={rows.length > 0} /> : rows.length === 0 && <NoSessions setup={setup} onJoin={() => setSettings("remote")} onStart={startWith} />)}
            </div>
          ) : (
            <Open.Provider value={open}>
              <Group {...columns} orientation="horizontal" className="h-full">
                <Panel id="chat" minSize={380}>
                  <div className="with-overview">
                  <div ref={pane} className="pane min-w-0 flex-1" inert={covered}>
                    <header className="head">
                      <Face row={row} />
                      <div>
                        <h1 className="cut" dir="auto">{row.name}</h1>
                        <small className="cut" title={row.cwd}>{model && canType ? <><button type="button" className="model" aria-label={t.changeModelNow(model)} title={t.changeModelNow(model)} onClick={changeModel}>{model}</button>{lower && <b className="instead">{t.loweredHere(modelName(lower))}</b>}<Where cwd={row.cwd} /></> : <>{model || t.agents[row.agent]}{lower && <b className="instead">{t.loweredHere(modelName(lower))}</b>}<Where cwd={row.cwd} /></>}</small>
                      </div>
                      {wide && <Flip name={t.overview} keys="Ctrl+I" i={DashboardSquare02Icon} on={showOverview} onClick={() => shortcut("i")} />}
                      {(first || side) && <Flip name={t.files} more={files.length ? t.nChanged(files.length) : undefined} keys="Ctrl+." i={Files01Icon} on={side !== null && !terminal} onClick={() => shortcut(".")} />}
                      <Flip name={t.terminal} keys="Ctrl+`" i={ComputerTerminal01Icon} on={terminal} onClick={toggleTerminal} />
                      {row.agent !== "other" && row.status !== "exited" && <RunThere name={row.name} cwd={row.cwd} />}
                      {row.status !== "exited" && <IconButton label={t.openCli} i={LinkSquare02Icon} onClick={() => acts.run("cli", row)} />}
                      <MoreMenu row={row} run={acts.run} />
                    </header>
                    {chat?.missing ? (
                      <Empty
                        title={row.agent !== "other" ? t.nothingSaid : t.noChat(t.agents[row.agent])}
                        text={row.agent !== "other" ? (locked ? t.nothingSaidLocked : t.nothingSaidText) : t.noChatText}
                      >
                        {row.agent === "other" && <Button className="soft mt-4" onClick={() => (pickTab("claude", false), setSide(null), setTerminal(() => true))}>{t.showScreen}</Button>}
                      </Empty>
                    ) : (
                      <Boundary of={items} fallback={<Empty title={t.notDrawn} text={t.notDrawnText} />}><Conversation key={row.name} items={items ?? []} loading={!items} earlier={chat?.earlier ?? false} row={row} now={now} running={running} sent={onWay.find((w) => !w.queued)?.at} jump={jump} news={news} own tokens={chat?.tokens} /></Boundary>
                    )}
                    <div className="dock">
                      <Opens>{unanswered && <p role="status" className="strip" title={data?.error ?? undefined}><Dots />{t.reconnecting}</p>}</Opens>
                      <Opens>{error && <Problem onClose={() => (setError(null), settle())}>{error}</Problem>}</Opens>
                      <Opens>{waiting && question && <Ask name={row.name} agent={t.agents[row.agent]} question={question} items={items ?? []} locked={locked} onError={setError} />}</Opens>
                      <Opens>{row.asks && <p className="strip asks"><Icon i={HelpCircleIcon} /><span className="min-w-0 flex-1">{t.asksYou}</span><Button onClick={() => void bridge.letBe(row.name).then(() => settle()).catch((e) => setError(String(e)))}>{t.letBe}</Button></p>}</Opens>
                      <Opens>{unreadable && <p className="strip bg-(--tint)">{t.unreadable(statusLine(row), row.name)}</p>}</Opens>
                      <Opens>{!waiting && menu && <MenuCard name={row.name} agent={t.agents[row.agent]} title={shown.at(-1)?.input} menu={menu} onMenu={turn} onError={setError} />}</Opens>
                      <Strip show={!showOverview} key={`runs ${row.name}`} row={row} now={now} onOpen={openWork} />
                      <Opens>{queued.length + wordless > 0 && <Queue title={t.queue(t.agents[row.agent])} messages={queued} wordless={wordless} onNow={sendQueued} />}</Opens>
                      {row.status === "exited" ? <Ended name={row.name} /> : locked ? (
                        <OldService>{t.readOnly}</OldService>
                      ) : <Composer key={row.name} row={row} blocked={waiting} menu={!!menu} shell={shown.some((g) => g.shell && !g.end)} locked={false} onError={setError} onNow={sendQueued} onResume={() => startWith("resume")} mode={modes[row.name] ?? null} onMode={changeMode} />}
                    </div>
                  </div>
                    {showOverview && <Overview row={row} now={now} items={items ?? []} made={made} changes={edits} onOpen={openWork} onShow={show} onJump={(item) => setJump({ item })} />}
                  </div>
                </Panel>
                {beside && room && (
                  <>
                    <Separator className="divider" aria-label={t.dividerLabel} />
                    <Panel id="side" defaultSize="50%" minSize={320}><Aside onKeyDown={escape}>{beside}</Aside></Panel>
                  </>
                )}
              </Group>
              {/* Only a closed one slides away. When room appears, the same thing is beside the chat at once. */}
              {(covered || !beside) && <Presence show={covered}>{(state, box) => <div ref={box} data-state={state} inert={state === "closed"} className="cover" onClick={(e) => e.target === e.currentTarget && away()}><div ref={cover} tabIndex={-1} onKeyDown={escape}>{beside}</div></div>}</Presence>}
            </Open.Provider>
          )}
        </main>
      </div>
      <Palette onTalks={talked.length || inGroup(rows).length > 1 ? () => setBetween(true) : undefined} onStopAll={inGroup(rows).length ? () => (setBetween(true), void stopEverybody(rows)) : undefined} row={row} run={acts.run} arrange={arrange} onStop={row?.status === "working" && !locked ? () => void bridge.interrupt(row.name).then(() => ended(row.name, "stopped")).catch((e) => setError(String(e))) : undefined} onModel={canType ? changeModel : undefined} onTalk={row && setup?.voice && !locked && row.status !== "exited" ? () => talk("click", row.name) : undefined} onFiles={first ? () => shortcut(".") : undefined} onOverview={wide ? () => shortcut("i") : undefined} onProject={() => setEditing("new")} onSettings={setSettings} onStart={startWith} open={palette} setOpen={setPalette} rows={rows} onSelect={choose} onFold={fold} onTerminal={toggleTerminal} made={made} files={files} onShow={show} />
    </div>
    </Mixed.Provider>
    </Arrange.Provider>
  );
}

function Aside(p: { onKeyDown: (e: React.KeyboardEvent) => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useCalm(box);
  return <div ref={box} className="aside h-full" {...p} />;
}

/** Opens and closes what is beside the chat. In a narrow pane only its icon is left. */
function Flip({ name, more, keys, i, on, onClick }: { name: string; more?: string; keys: string; i: IconSvgElement; on: boolean; onClick: () => void }) {
  return <Tip text={t.keyed(name, keys)}><Button className="flip" aria-label={t.keyed(more ? `${name}, ${more}` : name, keys)} aria-pressed={on} onClick={onClick}><Icon i={i} /><span className="hidden @min-[600px]:inline">{name}{more && <small className="ms-1.5 hidden! @min-[680px]:inline!">{more}</small>}</span></Button></Tip>;
}

/** " in ~/Projects/footbridge": cut at its start when there is no room, so the folder's own name stays. */
const Where = ({ cwd }: { cwd: string }) => <><span className="flex-none whitespace-pre">{t.agentIn("", "")}</span><span className="path" dir="rtl"><bdi dir="ltr">{shortPath(cwd)}</bdi></span></>;
export const TitleBar = () => <div className="bar" dir="ltr" data-tauri-drag-region><b data-tauri-drag-region>Marigold</b><WindowButtons /></div>;

/** Where Windows has them, as wide, and drawn like its own. */
function WindowButtons() {
  const [big, setBig] = useState(false);
  useEffect(() => bridge.onMaximized(setBig), []);
  const draw = (d: string) => <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden><path d={d} /></svg>;
  return (
    <div className="flex self-start">
      <button type="button" tabIndex={-1} aria-label={t.minimize} className="win" onClick={() => void bridge.window("minimize")}>{draw("M0 5.5h10")}</button>
      <button type="button" tabIndex={-1} aria-label={big ? t.restore : t.maximize} className="win" onClick={() => void bridge.window("maximize")}>{draw(big ? "M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" : "M.5.5h9v9h-9z")}</button>
      <button type="button" tabIndex={-1} aria-label={t.close} className="win x" onClick={() => void bridge.window("close")}>{draw("M0 0l10 10M10 0L0 10")}</button>
    </div>
  );
}

function Empty({ title, text, detail, alert, children }: { title: string; text: string; detail?: string; alert?: boolean; children?: ReactNode }) {
  return (
    <div role={alert ? "alert" : undefined} className="scroller grid min-h-0 flex-1 place-items-center overflow-y-auto p-8 text-center">
      <div className="max-w-md">
        <h1 dir="auto" className="text-balance [overflow-wrap:anywhere]">{title}</h1>
        <p className="mt-2 text-dim text-balance [overflow-wrap:anywhere]">{text}</p>
        {detail && <small dir="auto" className="mt-4 block select-text [overflow-wrap:anywhere]">{detail}</small>}
        {children}
      </div>
    </div>
  );
}

/** What you typed for a session that can't take it any more. */
function Unsent({ name }: { name: string }) {
  const text = draft(name);
  return text.trim() && (
    <div className="rounded-[18px] bg-lift px-5 py-2 text-start">
      <div className="flex items-center justify-between"><small>{t.notSent}</small><CopyButton className="-me-3" label={t.copyYours} text={() => text} /></div>
      <p dir="auto" className="scroller max-h-48 overflow-y-auto pb-2 whitespace-pre-wrap select-text [overflow-wrap:anywhere]">{text}</p>
    </div>
  );
}

const Ended = ({ name }: { name: string }) => <><p className="strip">{t.ended}</p><Unsent name={name} /></>;

/** The session you were in is no longer in the list. What you were typing is still here. */
const Gone = ({ name, others }: { name: string; others: boolean }) => (
  <Empty title={t.gone(name)} text={t.goneText(others)}>
    <div className="mt-6"><Unsent name={name} /></div>
  </Empty>
);

interface PaletteProps { row: Row | null; run: (a: Act, r: Row) => void; arrange: (c: Change) => void; onStop?: () => void; onModel?: () => void; onTalk?: () => void; onFiles?: () => void; onOverview?: () => void; onTalks?: () => void; onStopAll?: () => void; onProject: () => void; onSettings: (p: SettingsPage) => void; onStart: (how: "new" | "resume") => void; open: boolean; setOpen: (o: boolean) => void; rows: Row[]; onSelect: (n: string) => void; onFold: () => void; onTerminal: () => void; made: Output[]; files: Output[]; onShow: (o: Output) => void }

function Palette({ row, run: act, arrange, onStop, onModel, onTalk, onFiles, onOverview, onTalks, onStopAll, onProject, onSettings, onStart, open, setOpen, rows, onSelect, onFold, onTerminal, made, files, onShow }: PaletteProps) {
  const [typed, setTyped] = useState("");
  // At rest the last few; what you type is looked for in all of them, and in the files that were changed.
  // Those of the sessions that aren't open come from their files; what came the last time stays until it is there.
  const [all, setAll] = useState<Found[] | null>(null);
  const [looking, setLooking] = useState<"" | "now" | "failed">("");
  useEffect(() => {
    if (!open) return setTyped("");
    let live = true;
    setLooking("now");
    bridge.made().then((a) => live && (setAll(a), setLooking("")), () => live && setLooking("failed"));
    return () => void (live = false);
  }, [open]);
  const id = (o: Output) => o.url ?? o.path;
  const [here, there] = useMemo(() => {
    if (!typed.trim()) return [made.slice(0, 8), []];
    const had = new Set([...made, ...files].map(id));
    const more = (all ?? []).map((o) => ({ ...o, title: o.title || baseName(o.path) })).filter((o) => !(o.session === row?.name && had.has(id(o))));
    const hit = (o: Output) => found(typed, [o.title, baseName(o.path), o.path]) > 0;
    return [[...made, ...files, ...more.filter((o) => o.session === row?.name)].filter(hit).slice(0, 40), more.filter((o) => o.session !== row?.name && hit(o)).slice(0, 40)];
  }, [typed, all, made, files, row?.name]);
  const thing = (o: Output, from?: string) => <Command.Item key={`${from} ${id(o)}`} value={`artifact ${from ?? ""} ${id(o)}`} keywords={[o.title, baseName(o.path), o.path]} onSelect={run(() => onShow(o))}><Icon i={FILE_ICON[fileKind(o.path)]} /><span className="cut flex-none max-w-[60%]" dir="auto">{o.title}</span>{from ? <small className="cut flex-1" dir="auto">{from}</small> : typed.trim() && <small className="cut flex-1" dir="ltr">{shortPath(o.path)}</small>}</Command.Item>;
  const run = (f: () => void) => () => (setOpen(false), f());
  const line = (id: string, name: string, i: IconSvgElement, also: string[], go: () => void, keys?: string) => <Command.Item key={id} value={id} keywords={[name, ...also]} onSelect={run(go)}><Icon i={i} /><span className="cut flex-1" dir="auto">{name}</span>{keys && <small><kbd dir="ltr">{keys}</kbd></small>}</Command.Item>;
  return (
    <Command.Dialog open={open} onOpenChange={setOpen} label={t.find} filter={(_, typed, words) => found(typed, words ?? [])} overlayClassName="shade" contentClassName="find">
      <div className="find-in"><Icon i={Search01Icon} /><Command.Input placeholder={t.find} value={typed} onValueChange={setTyped} /></div>
      <Command.List className="scroller">
        {looking !== "now" && <Command.Empty>{t.findNothing}</Command.Empty>}
        <Command.Group heading={t.sessions}>
          {rows.map((r, i) => (
            <Command.Item key={r.name} value={`session ${r.name}`} keywords={[r.name, r.cwd]} onSelect={run(() => onSelect(r.name))}>
              <State status={r.status} failed={r.failed} still={!!quiet(r, Date.now())} />
              <span className="cut max-w-[55%] flex-none" dir="auto">{r.name}</span>
              <small className="cut flex-1" dir="auto">{statusLine(r)}</small>
              {i < 9 && <small><kbd dir="ltr">Ctrl+{i + 1}</kbd></small>}
            </Command.Item>
          ))}
        </Command.Group>
        {here.length > 0 && <Command.Group heading={typed.trim() ? t.filesHere : t.madeHere}>{here.map((o) => thing(o))}</Command.Group>}
        {row && (
          <Command.Group heading={t.thisSession(row.name)}>
            {onStop && line("stop what it does", t.stopNow, StopIcon, t.also.interrupt, onStop)}
            {onModel && line("model", t.changeModel, AiBrain01Icon, t.also.model, onModel)}
            {onFiles && line("files", t.files, Files01Icon, t.also.files, onFiles, "Ctrl+.")}
            {onOverview && line("overview", t.overview, DashboardSquare02Icon, t.also.overview, onOverview, "Ctrl+I")}
            {onTalk && line("talk", t.dictate, Mic01Icon, t.also.talk, onTalk)}
            {line("pin", row.pinned ? t.unpin : t.pin, row.pinned ? PinOffIcon : PinIcon, t.also.pin, () => arrange({ do: "pin", name: row.name, on: !row.pinned }))}
            {line("icon", t.iconMore, SmileIcon, t.also.icon, () => act("icon", row))}
            {actsOf(row).map((a) => line(a.act, a.name, a.i, t.also[a.act as keyof typeof t.also] ?? [], () => act(a.act, row), a.keys))}
          </Command.Group>
        )}
        <Command.Group heading={t.window}>
          <Command.Item value="new session" keywords={[t.newSession, ...t.also.newSession]} onSelect={run(() => onStart("new"))}><Icon i={Add01Icon} /><span className="flex-1">{t.newSession}</span><small><kbd dir="ltr">Ctrl+Shift+N</kbd></small></Command.Item>
          <Command.Item value="new project group" keywords={[t.newProject, ...t.also.project]} onSelect={run(onProject)}><Icon i={FolderAddIcon} /><span className="flex-1">{t.newProject}</span></Command.Item>
          <Command.Item value="settings" keywords={[t.settings, ...t.also.settings]} onSelect={run(() => onSettings("general"))}><Icon i={Settings02Icon} /><span className="flex-1">{t.settings}</span><small><kbd dir="ltr">Ctrl+,</kbd></small></Command.Item>
          <Command.Item value="skills turn on off" keywords={[t.skills, ...t.also.skills]} onSelect={run(() => onSettings("skills"))}><Icon i={SparklesIcon} /><span className="flex-1">{t.skills}</span></Command.Item>
          <Command.Item value="remote share sessions guest invite" keywords={[t.remote, t.sharing, t.remoteOther]} onSelect={run(() => onSettings("remote"))}><Icon i={UserMultiple02Icon} /><span className="flex-1">{t.remote}</span></Command.Item>
          {/* It asks nothing: only its own name leads to it, no word of a help text, and not "stop" alone. */}
          {onStopAll && (!typed.trim() || /ever|all/i.test(typed)) && <Command.Item value="stop everybody" keywords={[t.stopAll]} onSelect={run(onStopAll)}><Icon i={StopIcon} /><span className="flex-1">{t.stopAll}</span></Command.Item>}
          {onTalks && <Command.Item value="between sessions" keywords={[t.talks, t.talksAbout, "between sessions"]} onSelect={run(onTalks)}><Icon i={BubbleChatIcon} /><span className="flex-1">{t.talks}</span></Command.Item>}
          <Command.Item value="resume a conversation" keywords={[t.resume, ...t.also.resume]} onSelect={run(() => onStart("resume"))}><Icon i={WorkHistoryIcon} /><span className="flex-1">{t.resume}</span><small><kbd dir="ltr">Ctrl+Shift+R</kbd></small></Command.Item>
          <Command.Item value="show or hide the terminal" keywords={[t.toggleTerminal, ...t.also.terminal]} onSelect={run(onTerminal)}><Icon i={ComputerTerminal01Icon} /><span className="flex-1">{t.toggleTerminal}</span><small><kbd dir="ltr">Ctrl+`</kbd></small></Command.Item>
          <Command.Item value="fold or show the sidebar" keywords={[t.toggleSidebar, ...t.also.sidebar]} onSelect={run(onFold)}><Icon i={SidebarLeftIcon} /><span className="flex-1">{t.toggleSidebar}</span><small><kbd dir="ltr">Ctrl+B</kbd></small></Command.Item>
        </Command.Group>
        {/* Last: they come a moment later, and must not move what is there. */}
        {there.length > 0 && <Command.Group heading={t.filesThere}>{there.map((o) => thing(o, o.session))}</Command.Group>}
      </Command.List>
      {typed.trim() && looking && <p className="find-note" role="status">{looking === "now" ? t.lookingThere : t.notThere}</p>}
    </Command.Dialog>
  );
}
