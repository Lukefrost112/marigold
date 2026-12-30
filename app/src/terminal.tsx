import { FitAddon } from "@xterm/addon-fit";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal, type ITheme } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { Cancel01Icon } from "@hugeicons/core-free-icons";
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { bridge } from "./bridge";
import { t as words } from "./words";
import { baseName, fitFont, shortPath } from "./logic";
import type { Row } from "./types";
import { Button, IconButton } from "./ui";

const FONT = '"JetBrains Mono Variable", "Nerd Symbols", "Cascadia Mono", Consolas, monospace';

function theme(): ITheme {
  const css = getComputedStyle(document.documentElement);
  const c = (n: string) => css.getPropertyValue(`--${n}`).trim();
  const ansi = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"] as const;
  const t: ITheme = { background: c("panel"), foreground: c("text"), cursor: c("text"), cursorAccent: c("panel"), selectionBackground: c("strong-selection"), scrollbarSliderBackground: c("outline-strong"), scrollbarSliderHoverBackground: c("dim"), scrollbarSliderActiveBackground: c("dim") };
  ansi.forEach((n, i) => {
    t[n] = c(`ansi${i}`);
    t[`bright${n[0]!.toUpperCase()}${n.slice(1)}` as "brightRed"] = c(`ansi${i + 8}`);
  });
  return t;
}

/** Arabic words, with what stands between two of them. */
const ARABIC = /[\u0600-\u06ff\u0750-\u077f\u08a0-\u08ff\ufb50-\ufdff\ufe70-\ufefc]+(?:[\s\d.,:;!()\-\u2010-\u2014]+[\u0600-\u06ff\u0750-\u077f\u08a0-\u08ff\ufb50-\ufdff\ufe70-\ufefc]+)*/g;

/** One shell of yours. It outlives the panel: hiding it or switching chats changes nothing. */
class Mine {
  readonly host = document.createElement("div");
  readonly term = new Terminal({ allowProposedApi: true, fontFamily: FONT, fontSize: 13, lineHeight: 1.25, scrollback: 10_000, cursorBlink: !matchMedia("(prefers-reduced-motion: reduce)").matches, windowsPty: navigator.userAgent.includes("Windows") ? { backend: "conpty", buildNumber: 22631 } : undefined, theme: theme(), minimumContrastRatio: 4.5, linkHandler: { activate: (e, url) => this.follow(e, url) } });
  private fitter = new FitAddon();
  private webgl: WebglAddon | null = null;
  private id: number | null = null;
  private typed = "";
  private typing = false;
  private undrawn = 0;
  private drawn = false;
  private dead = false;
  private shown = false;
  private reaper = 0;
  /** A key was pressed or something pasted in it: from then on only you end it. */
  used = false;
  /** Exit code, or why it could not start. */
  /** The shell's exit code, or what went wrong. */
  ended: number | string | null = null;
  onEnd: (() => void) | null = null;

  constructor(readonly cwd: string) {
    this.host.className = "h-full w-full";
    this.term.loadAddon(this.fitter);
    this.term.loadAddon(new Unicode11Addon());
    this.term.unicode.activeVersion = "11";
    this.term.loadAddon(new WebLinksAddon((e, url) => this.follow(e, url)));
    this.term.onData((d) => this.type(d));
    this.term.onResize(({ cols, rows }) => this.id !== null && void bridge.termResize(this.id, cols, rows));
    this.term.attachCustomKeyEventHandler((e) => this.key(e));
    const use = (e: Event) => void ((e as KeyboardEvent).key === "Control" || (e as KeyboardEvent).code === "Backquote" || (this.used = true));
    for (const n of ["keydown", "paste", "drop"]) this.host.addEventListener(n, use, true);
  }

  private follow(e: MouseEvent, url: string) {
    if (e.ctrlKey || e.metaKey) void bridge.openLink(url).catch(() => {});
  }

  /** What belongs to the window and not to the shell. */
  private key(e: KeyboardEvent): boolean {
    if (!e.ctrlKey || e.altKey) return true;
    if (e.code === "Backquote") return false;
    const c = e.code === "KeyC";
    if (c && (e.shiftKey || this.term.hasSelection())) {
      if (e.type === "keydown" && this.term.hasSelection()) {
        void navigator.clipboard.writeText(this.term.getSelection());
        this.term.clearSelection();
      }
      e.preventDefault();
      return false;
    }
    // Left to the browser, which then pastes into the terminal.
    return e.code !== "KeyV";
  }

  /** In order and in one piece: the next keys wait for the last ones to arrive. */
  private type(data: string) {
    // Typed at a shell that has ended: it must not run in the next one.
    if (this.ended !== null) return;
    this.typed += data;
    void this.pump();
  }
  private async pump() {
    if (this.typing || this.id === null) return;
    this.typing = true;
    while (this.typed && this.id !== null) {
      const now = this.typed;
      this.typed = "";
      await bridge.termInput(this.id, now).catch(() => {});
    }
    this.typing = false;
  }

  show(into: HTMLElement, focus: boolean) {
    this.shown = true;
    clearTimeout(this.reaper);
    into.append(this.host);
    if (!this.drawn) {
      this.drawn = true;
      this.term.open(this.host);
      // It draws letter by letter from the left. Arabic drawn as one piece is joined and in its own order.
      // Never a piece of one letter: xterm 6 then draws it again and again over the rest of the line.
      this.term.registerCharacterJoiner((line) => Array.from(line.matchAll(ARABIC), (m): [number, number] => [m.index, m.index + m[0].length]).filter(([from, to]) => to - from > 1));
      this.fit();
      void this.start();
    }
    try {
      this.webgl = new WebglAddon();
      this.webgl.onContextLoss(() => this.dropWebgl());
      this.term.loadAddon(this.webgl);
    } catch {
      this.webgl = null; // it draws without the graphics card then
    }
    this.fit();
    if (focus) this.term.focus();
  }
  private dropWebgl() {
    // Given back now, not when the browser gets to it: it has room for only 16.
    for (const c of this.host.querySelectorAll("canvas")) c.getContext("webgl2")?.getExtension("WEBGL_lose_context")?.loseContext();
    this.webgl?.dispose();
    this.webgl = null;
  }
  hide() {
    this.shown = false;
    this.dropWebgl();
    this.host.remove();
    this.reap();
  }
  /** One that was only looked at, or that has ended, is not kept for ever. */
  private reap() {
    clearTimeout(this.reaper);
    if (!this.shown && (!this.used || this.ended !== null)) this.reaper = window.setTimeout(() => this.dispose(), 60_000);
  }
  private dispose() {
    this.dead = true;
    if (this.id !== null) void bridge.termClose(this.id);
    this.id = null;
    if (mine.get(this.cwd) === this) mine.delete(this.cwd);
    this.term.dispose();
  }
  fit() {
    const size = this.fitter.proposeDimensions();
    if (size && size.cols > 1 && size.rows > 0 && this.host.clientHeight > 20) this.fitter.fit();
  }

  async start() {
    this.ended = null;
    this.onEnd?.();
    try {
      const id = await bridge.termOpen(this.cwd, this.term.cols, this.term.rows, (e) => {
        if (this.dead) return;
        if (typeof e === "number") return this.end(e);
        this.term.write(e, () => {
          this.undrawn += e.length;
          if (this.undrawn < 32 * 1024 || this.id === null) return;
          void bridge.termDrawn(this.id, this.undrawn);
          this.undrawn = 0;
        });
      });
      if (this.dead) return void bridge.termClose(id);
      if (this.ended !== null) return; // ended before its number came back
      this.id = id;
      void bridge.termResize(id, this.term.cols, this.term.rows);
      void this.pump();
    } catch (e) {
      this.end(String(e));
    }
  }
  private end(why: number | string) {
    this.id = null;
    this.typed = "";
    this.undrawn = 0;
    this.ended = why;
    this.onEnd?.();
    this.reap();
  }
  restart() {
    this.term.reset();
    this.term.focus();
    void this.start();
  }
}

/** One per folder, so a renamed session keeps its terminal. */
const mine = new Map<string, Mine>();
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => mine.forEach((m) => (m.term.options.theme = theme())));
// Settings > Theme.
window.addEventListener("marigold-theme", () => mine.forEach((m) => (m.term.options.theme = theme())));

function MyTerminal({ cwd, grab }: { cwd: string; grab: RefObject<boolean> }) {
  const box = useRef<HTMLDivElement>(null);
  const [ended, setEnded] = useState<number | string | null>(null);
  const why = ended === 0 ? words.shellEnded : typeof ended === "number" ? words.shellCode(ended) : ended ?? "";
  const [ready, setReady] = useState(false);
  useEffect(() => {
    // Measured before its font is there, every letter would sit wrong.
    void Promise.allSettled([document.fonts.load('13px "JetBrains Mono Variable"'), document.fonts.load('13px "Nerd Symbols"', "\ue0b0")]).then(() => setReady(true));
  }, []);
  useLayoutEffect(() => {
    if (!ready) return;
    let t = mine.get(cwd);
    if (!t) mine.set(cwd, (t = new Mine(cwd)));
    const m = t;
    m.onEnd = () => setEnded(m.ended);
    setEnded(m.ended);
    m.show(box.current!, grab.current);
    grab.current = false;
    let wait = 0;
    const o = new ResizeObserver(() => {
      clearTimeout(wait);
      wait = window.setTimeout(() => m.fit(), 40);
    });
    o.observe(box.current!);
    return () => {
      clearTimeout(wait);
      o.disconnect();
      m.onEnd = null;
      m.hide();
    };
  }, [cwd, ready, grab]);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div ref={box} dir="ltr" className="min-h-0 flex-1 overflow-hidden pt-1 pb-4 pl-6" />
      {ended !== null && (
        <div role="status" className="strip">
          <span className="cut flex-1 text-dim" dir="auto" title={why}>{why}</span>
          <Button className="soft" onClick={() => mine.get(cwd)?.restart()}>{words.startAgain}</Button>
        </div>
      )}
    </div>
  );
}

/** Under this the letters can't be read: the lines wrap instead. */
const SMALL = 11;
/** A line that is only drawn, such as the frame of a box. */
const drawn = (l: string) => /^[\s─━═▔▁╌╭╮╰╯│┃┌┐└┘├┤]+$/.test(l);

/** What Claude's own terminal shows now. Reading it never resizes it, so its letters shrink to fit the panel. */
function ClaudeScreen({ row }: { row: Row }) {
  const [screen, setScreen] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [width, setWidth] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let live = true;
    let timer = 0;
    setScreen(null);
    const read = async () => {
      try {
        const s = await bridge.screen(row.name);
        if (live) (setScreen(s), setError(null));
      } catch (e) {
        if (live) setError(String(e));
      }
      if (live) timer = window.setTimeout(read, 700);
    };
    void read();
    return () => ((live = false), clearTimeout(timer));
  }, [row.name]);
  // The latest lines are at the end; stay there unless scrolled up.
  const end = useRef(true);
  useLayoutEffect(() => {
    if (end.current) box.current!.scrollTop = box.current!.scrollHeight;
  }, [screen, width]);
  useLayoutEffect(() => {
    const o = new ResizeObserver(([e]) => setWidth(e!.contentRect.width));
    o.observe(box.current!);
    return () => o.disconnect();
  }, []);
  // A few px less: some systems round the width of a letter up.
  const size = screen === null ? 0 : fitFont(screen, width - 6);
  const wrap = size < SMALL;
  return (
    <div ref={box} onScroll={(e) => (end.current = e.currentTarget.scrollHeight - e.currentTarget.scrollTop - e.currentTarget.clientHeight < 4)} tabIndex={0} role="region" dir="ltr" aria-label={words.screenReadOnly(row.name)} className="scroller mr-3 mb-4 ml-6 min-h-0 flex-1 overflow-auto pt-1">
      {error ? <p dir="auto" className="text-danger">{error}</p> : screen !== null && (
        <pre className="leading-[1.4] select-text" style={{ fontSize: wrap ? 13 : size }}>
          {wrap ? screen.split("\n").map((l, i) => <div key={i} className={drawn(l) ? "overflow-hidden" : "whitespace-pre-wrap [overflow-wrap:anywhere]"}>{l || " "}</div>) : screen}
        </pre>
      )}
    </div>
  );
}

/** A path: your terminal in a folder that no session is in any more. */
export type TermTab = "mine" | "claude" | `/${string}`;

/** `grab`: the shell may take the keyboard when it shows next. */
export function TerminalPanel({ row, folders, tab: wanted, setTab, grab, onClose }: { row: Row; folders: ReadonlySet<string>; tab: TermTab; setTab: (t: TermTab, focus: boolean) => void; grab: RefObject<boolean>; onClose: () => void }) {
  const left = [...mine.values()].filter((m) => m.used && m.ended === null && !folders.has(m.cwd)).map((m) => m.cwd as `/${string}`);
  const tabs: [TermTab, string][] = [["mine", words.yourTerminal], ["claude", words.screenOf(row.name)], ...left.map((f): [TermTab, string] => [f, words.terminalIn(baseName(f))])];
  const tab = tabs.some(([t]) => t === wanted) ? wanted : "mine";
  const cwd = tab === "mine" || tab === "claude" ? row.cwd : tab;
  return (
    <section aria-label={words.terminal} className="pane h-full">
      <header className="ps-3!">
        <div role="tablist" aria-label={words.whichTerminal} className="flex min-w-0 flex-1 items-center gap-1" onKeyDown={(e) => {
          if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
          const at = tabs.findIndex(([t]) => t === tab) + (e.key === "ArrowRight" ? 1 : -1);
          const next = tabs[(at + tabs.length) % tabs.length]![0];
          setTab(next, false);
          e.currentTarget.querySelector<HTMLElement>(`[data-tab="${CSS.escape(next)}"]`)?.focus();
        }}>
          {tabs.map(([t, label]) => (
            <button key={t} type="button" role="tab" data-tab={t} aria-selected={tab === t} tabIndex={tab === t ? 0 : -1} title={t === "claude" ? words.screenHint : shortPath(t === "mine" ? row.cwd : t)} onClick={(e) => (t === tab ? e.currentTarget.closest("section")!.querySelector("textarea")?.focus() : setTab(t, true))} className="btn min-w-0 flex-initial px-3">
              <span className="cut">{label}</span>
            </button>
          ))}
        </div>
        <IconButton label={words.keyed(words.hideTerminal, "Ctrl+`")} i={Cancel01Icon} onClick={onClose} />
      </header>
      {tab === "claude" ? <ClaudeScreen row={row} /> : <MyTerminal cwd={cwd} grab={grab} />}
    </section>
  );
}
