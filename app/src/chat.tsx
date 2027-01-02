import { Alert02Icon, ArrowDown02Icon, ArrowRight01Icon, BotIcon, CommandLineIcon, File01Icon, LayoutRightIcon, PencilEdit02Icon, PuzzleIcon, Search01Icon } from "@hugeicons/core-free-icons";
import { draft, setDraft, useDraft } from "./drafts";
import { Fragment, memo, useContext, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import { asked, bareCommand, baseName, blocks, cards, changed, commandIn, counted, fileKind, group, modelName, ownWords, pressed, quiet, short, since, toolsLine, toolWords, waitsFor, type Block } from "./logic";
import { CopyButton, Markdown, Open } from "./markdown";
import { coloured, FILE_ICON, Lines } from "./side";
import type { Item, Output, Question, Row, ToolItem } from "./types";
import { focusChat, sinceOnward } from "./focus";
import { appear, glide, Opens, Presence, resize, still, zoom } from "./motion";
import { lively, shape } from "./verbs";
import { Find, ranges, type Hit } from "./find";
import { Button, cn, Dots, Icon, IconButton } from "./ui";

const KINDS: Record<ReturnType<typeof group>, typeof ArrowRight01Icon> = { bash: CommandLineIcon, edit: PencilEdit02Icon, read: File01Icon, search: Search01Icon, agent: BotIcon, other: PuzzleIcon };
/** What sort of step it is, by its picture and colour. Never marigold: that means "this needs you". */
const Kind = ({ of }: { of: ReturnType<typeof group> }) => <span className="kind" data-kind={of} aria-hidden><Icon i={KINDS[of]} size={15} /></span>;

function Tool({ tool }: { tool: ToolItem }) {
  const [open, setOpen] = useState(false);
  const { file } = useContext(Open);
  const g = group(tool.name);
  const path = g === "edit" || g === "read" ? tool.files[0] : undefined;
  const [verb, what] = toolWords(tool);
  const command = g === "bash" && verb && tool.detail.text ? bareCommand(tool.detail.text) : "";
  const html = useMemo(() => (command ? coloured(command.slice(0, 200), "bash") : null), [command]);
  const [add, del] = useMemo(() => (g === "edit" && (tool.lines || !tool.detail.cut) ? counted(tool) : [0, 0]), [g, tool]);
  return (
    <div className="step">
      <div className="flex items-center gap-1">
        <button type="button" aria-expanded={open} data-running={!tool.result || undefined} onClick={() => setOpen(!open)} className="fold">
          <Kind of={g} />
          <span className="cut" dir="auto" title={path}>{verb && <>{verb} </>}{command ? (html ? <code dir="ltr" dangerouslySetInnerHTML={{ __html: html }} /> : <code dir="ltr">{command}</code>) : <b>{path ? baseName(path) : what}</b>}</span>
          {add > 0 && <i className="add">+{add}</i>}{del > 0 && <i className="del">−{del}</i>}
          {!tool.result ? <span className="sr-only">{t.running}</span> : tool.result.error && <em>{t.failed}</em>}
          <Icon i={ArrowRight01Icon} size={16} />
        </button>
        {path && <IconButton label={t.showFileBeside(baseName(path))} i={LayoutRightIcon} size={16} className="small" onClick={() => file(path)} />}
      </div>
      <Opens>{open && <Detail tool={tool} />}</Opens>
    </div>
  );
}

/** What went in and what came out: one box, a line between the two. */
function Detail({ tool }: { tool: ToolItem }) {
  const { result: r, detail: d } = tool;
  const out = r?.text.text || (r?.images ? t.images(r.images) : "");
  const lines = useMemo(() => (group(tool.name) === "edit" ? changed(d.text, d.cut) : []), [tool.name, d]);
  const bash = group(tool.name) === "bash";
  return (
    <div className="detail">
      {lines.length > 0 ? <div className="scroller max-h-80 overflow-auto pt-3" tabIndex={0}><Lines lines={lines} cut={d.cut} /></div> : d.text && <Part text={d.text} cut={d.cut} lang={bash ? "bash" : undefined} copy={bash ? t.copyCommand : t.copyChange} />}
      {out && !(lines.length > 0 && !r?.error) && <Part text={out} cut={!!r?.text.cut} copy={t.copyOutput} out />}
      {!out && (!r || !d.text || bash) && <p>{r ? t.noOutput : t.stillRunning}</p>}
    </div>
  );
}

/** Text from a terminal. A long one shows its beginning, and the rest when asked: a box that scrolls catches the wheel on the way past. */
export function Part({ text, cut, lang, copy, out }: { text: string; cut: boolean; lang?: string; copy: string; out?: boolean }) {
  const pre = useRef<HTMLPreElement>(null);
  const [long, setLong] = useState(false);
  const [all, setAll] = useState(false);
  const was = useRef(0);
  const shown = text.replace(/\s+$/, "");
  const html = useMemo(() => (lang ? coloured(shown, lang) : null), [shown, lang]);
  useLayoutEffect(() => {
    const el = pre.current!;
    if (was.current) resize(el, was.current, el.offsetHeight), (was.current = 0);
    else setLong(el.scrollHeight > el.clientHeight + 4);
  }, [shown, all]);
  const words = { dir: "ltr" as const, ref: pre, "data-long": (long && !all) || undefined, "data-all": all || undefined, className: "scroller", tabIndex: all ? 0 : undefined };
  return (
    <div className="part" data-out={out || undefined}>
      {html === null ? <pre {...words}>{shown}{cut && <Cut />}</pre> : <pre {...words} dangerouslySetInnerHTML={{ __html: html + (cut ? `\n<span class="text-dim">${t.cutHere}</span>` : "") }} />}
      {long && <button type="button" className="more" aria-expanded={all} onClick={() => { was.current = pre.current!.offsetHeight; if (all) pre.current!.scrollTop = 0; setAll(!all); }}>{all ? t.showLess : t.showAllLines(shown.split("\n").length)}</button>}
      <CopyButton label={copy} text={() => text} />
    </div>
  );
}
const Cut = () => <span className="text-dim">{"\n"}{t.cutHere}</span>;

/** Something to look at: it opens beside the chat. */
function Card({ o }: { o: Output }) {
  const { file } = useContext(Open);
  const kind = fileKind(o.path);
  return (
    <button type="button" onClick={() => file(o.path)} className="output">
      <Icon i={FILE_ICON[kind]} />
      <span className="min-w-0"><span className="cut" dir="auto">{o.title}</span><small className="cut block">{o.url ? t.onClaude(t.kinds[kind]) : t.kinds[kind]}</small></span>
    </button>
  );
}

const Tools = memo(
  function Tools({ tools }: { tools: ToolItem[] }) {
    const [open, setOpen] = useState(false);
    const failed = tools.filter((x) => x.result?.error).length;
    const made = cards(tools);
    const kinds = [...new Set(tools.map((x) => group(x.name)))].slice(0, 4);
    return (
      <div className="flex flex-col gap-3">
        {/* One call needs no list. */}
        {tools.length === 1 ? <Tool tool={tools[0]!} /> : (
          <div>
            <button type="button" aria-expanded={open} data-running={tools.some((x) => !x.result) || undefined} onClick={() => setOpen(!open)} className="fold">
              <span className="kinds">{kinds.map((k) => <Kind key={k} of={k} />)}</span>
              <span className="cut" dir="auto">{toolsLine(tools)}</span>
              {failed > 0 && <em>{t.failedCount(failed)}</em>}
              <Icon i={ArrowRight01Icon} size={16} />
            </button>
            <Opens>{open && <div className="steps">{tools.map((x, i) => <Tool key={x.id || i} tool={x} />)}</div>}</Opens>
          </div>
        )}
        {made.slice(-4).map((o) => <Card key={o.path} o={o} />)}
        {made.length > 4 && <small>{t.moreMade(made.length - 4)}</small>}
      </div>
    );
  },
  (a, b) => a.tools.length === b.tools.length && a.tools.every((x, i) => x === b.tools[i]),
);

const Turn = memo(function Turn({ item }: { item: Exclude<Item, ToolItem | { kind: "advice" }> }) {
  if (item.kind === "note" && item.model) {
    const { from, to, lowered } = item.model;
    return lowered ? <p className="lowered"><Icon i={ArrowDown02Icon} size={18} /><span>{t.lowered(modelName(from), modelName(to))}</span></p> : <small className="block text-center">{t.nowAnswers(modelName(to))}</small>;
  }
  if (item.kind === "note") return <small className="cut block text-center" dir="auto" title={item.text}>{item.text}</small>;
  if (item.kind === "reply") {
    return (
      <div className="group/turn relative">
        <Markdown text={item.cut ? item.text + `\n\n*${t.cutHere}*` : item.text} />
        <div className="absolute -top-0.5 start-full hidden ps-1 opacity-0 group-hover/turn:opacity-100 focus-within:opacity-100 @min-[790px]:block"><CopyButton label={t.copyReply} text={() => item.text} /></div>
      </div>
    );
  }
  if (item.kind === "command") return <Ran item={item} />;
  return <Said item={item} />;
});

/** Claude asked its advisor: that it did, whom, for how long. */
function Advised({ item: a, now }: { item: Extract<Item, { kind: "advice" }>; now: number }) {
  const [open, setOpen] = useState(false);
  const over = a.until_ms !== null;
  return (
    <div>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="fold">
        <Icon i={ArrowRight01Icon} size={16} />
        <span className="cut">{t.advisor(a.model ? modelName(a.model) : "", over)}</span>
        <small className="flex-none tabular-nums" aria-hidden={!over}>{since(a.since_ms, a.until_ms ?? now)}</small>
        {a.failed && <em>{t.failed}</em>}
      </button>
      <Opens>{open && <div className="ps-6 pt-1">{a.text ? <Markdown text={a.text.text} /> : <p className="text-dim">{a.failed ? t.advisorFailed : over ? t.advisorSealed : t.advisorAsking}</p>}</div>}</Opens>
    </div>
  );
}

/** A command, and what came of it. */
function Ran({ item: { input, output, cut, going } }: { item: Extract<Item, { kind: "command" }> }) {
  const plain = output === "Unknown command" ? t.commandUnknown : output === "" ? (input.startsWith("!") ? t.noOutput : t.commandDone) : going && t.commandGoing[going];
  return (
    <div className="flex flex-col gap-3">
      <div className="you self-end"><code dir="ltr" className="block whitespace-pre-wrap select-text cursor-auto [overflow-wrap:anywhere]">{input}</code></div>
      {plain ? <small>{plain}</small> : output && (output.includes("\n") || input.startsWith("!") ? (
        <div className="detail ran"><Part text={output} cut={cut} copy={t.copyOutput} out /></div>
      ) : <Markdown text={output} />)}
    </div>
  );
}

/** The pictures of a message. Until Claude has it, their paths stand in its words. */
function pictures(item: Extract<Item, { kind: "you" }>): { pics: string[]; text: string } {
  const pics = item.pics ?? (item.going ? [...item.text.matchAll(/'(\/[^'\n]+\.(?:png|jpe?g|gif|webp))'|(\/\S+\.(?:png|jpe?g|gif|webp))(?=\s|$)/gi)].map((m) => (m[1] ?? m[2])!) : []);
  if (!pics.length) return { pics, text: item.text };
  const text = item.pics ? item.text.replace(/^(\s*\[Image #\d+\])+/, "") : pics.reduce((s, p) => s.replace(`'${p}'`, "").replace(p, ""), item.text);
  return { pics, text: text.trim() };
}

function Shot({ path }: { path: string }) {
  const { file } = useContext(Open);
  const [src, set] = useState<string | null | undefined>();
  useEffect(() => {
    let on = true;
    void bridge.showFile(path, "/").then((s) => on && set(s.served ? `${bridge.servedUrl(s.served)}?${s.stamp}` : null), () => on && set(null));
    return () => void (on = false);
  }, [path]);
  if (src === null) return <small className="shot-gone" title={path}>{t.pictureGone}</small>;
  return <button type="button" className="shot" aria-label={t.showFileBeside(baseName(path))} title={baseName(path)} onClick={() => file(path)}>{src && <img src={src} alt="" onError={() => set(null)} />}</button>;
}

/** What you (or another session) said. A long paste is folded: it is yours, you know it. */
function Said({ item }: { item: Extract<Item, { kind: "you" }> }) {
  const { pics, text } = pictures(item);
  const long = text.length > 1200 || text.split("\n").length > 14;
  const [all, setAll] = useState(false);
  return (
    <div className="flex flex-col items-end gap-1">
      {item.from && <small>{item.from.startsWith("guest:") ? t.fromGuest(item.from.slice(6)) : t.from(item.from === "owner" ? t.ownerSays : item.from)}</small>}
      {pics.length > 0 && <div className="shots">{pics.map((p) => <Shot key={p} path={p} />)}</div>}
      {text && <div className={cn("you", item.from && "from")} data-going={item.going || undefined} title={item.going ? t.onItsWay : undefined}>
        <div dir="auto" className={cn("each select-text cursor-auto [overflow-wrap:anywhere]", long && !all && "folded")}>
          <Markdown text={text} typed />{item.cut && <span className="text-dim"> {t.cutHere}</span>}
        </div>
        {long && <button type="button" aria-expanded={all} onClick={() => setAll(!all)} className="link mt-1.5">{all ? t.showLess : t.showAll}</button>}
      </div>}
    </div>
  );
}

/** A new message of yours starts a new part; what follows belongs to it. */
function gap(b: Block, before: Block | undefined): string {
  if (!before) return "";
  const quiet = (x: Block) => x.kind === "tools" || x.item.kind === "reply" || x.item.kind === "advice";
  if (!quiet(b)) return "mt-8";
  if (!quiet(before)) return "mt-5";
  return "mt-4";
}

/** So many pieces are drawn at once when you come to a chat: more than a window full. The others a moment later, and more as you
 *  scroll up. */
const FIRST = 16;
const PAGE = 80;

/** Where you were in each chat when you went to another one. */
const spots = new Map<string, { count: number; end: boolean; key: string; off: number }>();

/** `running`: a command is on its way since then, and Claude's status doesn't say so yet. `jump`: go to this one of `items`. */
export function Conversation({ items, loading, earlier, row, now, running, sent, jump, news = -1, own, tokens }: { items: Item[]; loading: boolean; earlier: boolean; row: Row; now: number; running?: number; /** You sent something, and Claude hasn't begun. */ sent?: number; jump?: { item: number } | null; /** What came while you were elsewhere begins with this one of `items`. */ news?: number; /** Written in this turn so far. */ tokens?: number; /** The session's own chat: it keeps your place, and can be searched. */ own?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);
  const top = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const at = useRef(0);
  const hand = useRef(-1e9); // when a person last touched it
  const held = useRef(false);
  const touched = (e: { timeStamp: number }) => void (hand.current = e.timeStamp);
  // Up is up from the first pixel. Judged by where the page had got to, a gentle finger never got away from an answer that was still coming.
  const leave = () => void (box.current!.scrollTop > 0 && (stick.current = false));
  useEffect(() => {
    const up = () => (held.current = false);
    window.addEventListener("pointerup", up);
    return () => window.removeEventListener("pointerup", up);
  }, []);
  const [away, setAway] = useState(false);
  const [drawn, setDrawn] = useState(FIRST);
  const list = useMemo(() => blocks(items), [items]);
  // What comes at the end takes nothing away at the beginning while somebody reads there.
  const [long, setLong] = useState(list.length);
  if (long !== list.length) {
    if (!loading && !stick.current && list.length > long) setDrawn((n) => n + list.length - long);
    setLong(list.length);
  }
  const from = Math.max(0, list.length - drawn);
  const fresh = news < 0 ? undefined : list.find((b) => Number(b.key.slice(1)) >= news)?.key;
  // It notes where it went: its own way down must not look like a person's, who comes back to the end.
  const bottom = () => {
    const el = box.current;
    if (el) (el.scrollTo({ top: el.scrollHeight }), (at.current = el.scrollTop));
  };
  // What comes while you watch: the page moves up for it, and it is there. What was here before you came doesn't arrive.
  const seen = useRef<{ last: string | undefined; fresh: string | undefined } | null>(null);
  useLayoutEffect(() => {
    if (loading) return;
    const el = inner.current!, before = seen.current, last = list.at(-1)?.key;
    seen.current = { last, fresh };
    // It came while you were elsewhere: it is there.
    if (fresh !== before?.fresh) return;
    const by = before ? list.length - list.findIndex((b) => b.key === before.last) - 1 : 0;
    // More than a few at once is another chat (after /clear, or a long wait), not news.
    if (!before || before.last === undefined || last === before.last || by < 1 || by > 4 || !stick.current || still()) return;
    const on = parseFloat(getComputedStyle(el).translate.split(" ")[1] ?? "0") || 0;
    // What is new is drawn before it is measured: with the height guessed for it, the page went down first and then up.
    const come = [...el.querySelectorAll<HTMLElement>(":scope > .turn")].slice(-by);
    for (const t of come) t.style.contentVisibility = "visible";
    // As far as the page really moves: a short chat stays where it is.
    const top = box.current!.scrollTop;
    bottom();
    const moved = box.current!.scrollTop - top, from = Math.min(on + Math.max(0, moved), 200);
    if (from > 1) glide(el, 0, from);
    for (const t of come) appear(t);
  }, [list, loading]);
  // Follow the end while the reader is at it; never pull them back down.
  useEffect(() => {
    const o = new ResizeObserver(() => {
      // Another chat is shown: this one's box is gone a moment before its effects end.
      const el = box.current;
      if (!el) return;
      if (stick.current) return bottom();
      setAway(el.scrollHeight - el.scrollTop - el.clientHeight >= 60);
    });
    o.observe(inner.current!);
    o.observe(box.current!);
    return () => o.disconnect();
  }, []);
  // Near the top: draw more, and stay on the same line.
  const height = useRef(0);
  const more = (to: (n: number) => number) => {
    if (!stick.current) height.current = box.current!.scrollHeight - box.current!.scrollTop;
    setDrawn(to);
  };
  useEffect(() => {
    if (loading || drawn >= PAGE) return;
    const id = requestIdleCallback(() => more((n) => Math.max(n, PAGE)), { timeout: 1000 });
    return () => cancelIdleCallback(id);
  }, [loading]);
  useEffect(() => {
    if (from === 0) return;
    const o = new IntersectionObserver(([e]) => {
      if (!e!.isIntersecting || stick.current) return;
      more((n) => n + PAGE);
    }, { root: box.current, rootMargin: "600px" });
    o.observe(top.current!);
    return () => o.disconnect();
  }, [from]);
  useLayoutEffect(() => {
    if (height.current) box.current!.scrollTop = box.current!.scrollHeight - height.current;
    height.current = 0;
  }, [drawn]);
  /** Go to this piece. `off`: so far under the upper edge; else its beginning is there. `hit`: to the place that was looked for in it. */
  const to = useRef<{ key: string; off?: number; line?: boolean; hit?: Hit } | null>(null);
  const went = useRef(0);
  // A search draws alone: without this the page went to what it found only with the clock's next second.
  const [, look] = useReducer((n: number) => n + 1, 0);
  const goTo = (go: NonNullable<typeof to.current>): boolean => {
    const i = list.findIndex((b) => b.key === go.key);
    if (i < 0) return false;
    stick.current = false;
    to.current = go;
    if (i < from) setDrawn(list.length - i + 10);
    return true;
  };
  useLayoutEffect(() => void (jump && goTo({ key: `i${jump.item}` })), [jump]);
  // Back in a chat: where you were in it. One that is shorter now is another one (/clear).
  const count = useRef(items.length);
  if (!loading) count.current = items.length;
  const came = useRef(false);
  useLayoutEffect(() => {
    if (loading || came.current) return;
    came.current = true;
    const spot = own && spots.get(row.name);
    if (spot && !spot.end && items.length >= spot.count) goTo({ key: spot.key, off: spot.off });
  }, [loading]);
  useLayoutEffect(() => {
    if (!own) return;
    const el = box.current!, all = inner.current!;
    return () => {
      if (!came.current) return;
      const edge = el.getBoundingClientRect().top;
      const first = [...all.querySelectorAll<HTMLElement>(":scope > .turn")].map((x) => [x, x.getBoundingClientRect()] as const).find(([, r]) => r.bottom > edge);
      if (first) spots.set(row.name, { count: count.current, end: stick.current, key: first[0].dataset.key!, off: (first[1].top - edge) / zoom() });
    };
  }, []);
  // You were at the end, and more came than fits: from where it begins.
  useLayoutEffect(() => {
    if (!fresh || !stick.current) return;
    const line = inner.current!.querySelector(":scope > .new-here");
    if (!line || inner.current!.getBoundingClientRect().bottom - line.getBoundingClientRect().top > box.current!.getBoundingClientRect().height) goTo({ key: fresh, off: 80, line: true });
    else bottom();
  }, [fresh]);
  useLayoutEffect(() => {
    const go = to.current, el = go && inner.current!.querySelector<HTMLElement>(`:scope > [data-key="${go.key}"]`);
    if (!el) return;
    to.current = null;
    const mine = ++went.current, since = performance.now();
    const mark = go.line ? el.previousElementSibling! : el;
    const place = () => {
      const frame = box.current?.getBoundingClientRect();
      if (!frame || to.current) return;
      if (go.off === undefined && !go.hit) return el.scrollIntoView();
      let at = mark.getBoundingClientRect().top, off = go.off ?? 0;
      if (go.hit) {
        const all = ranges(el, go.hit.typed), r = all[Math.min(go.hit.nth, all.length - 1)]?.getBoundingClientRect();
        // In the part of a long message that is folded away.
        const fold = el.querySelector(".folded");
        if (r && fold && r.bottom > fold.getBoundingClientRect().bottom) el.querySelector<HTMLElement>("button[aria-expanded=false]")?.click();
        // Seen already: nothing moves.
        if (r && r.top > frame.top + 60 && r.bottom < frame.bottom - 40) return;
        if (r) (at = r.top), (off = frame.height / zoom() / 3);
      }
      box.current!.scrollTop += (at - frame.top) / zoom() - off;
    };
    // What is off screen has a guessed height until it is drawn: look again when it has been.
    place();
    requestAnimationFrame(() => (place(), requestAnimationFrame(() => {
      place();
      const b = box.current;
      if (b) setAway(b.scrollHeight - b.scrollTop - b.clientHeight >= 60);
      // Some of it gets its height a few frames later still. The place is held for a second, or until a person moves the page.
      const hold = () => {
        if (mine !== went.current || hand.current > since || stick.current || performance.now() - since > 1000) return;
        place();
        requestAnimationFrame(hold);
      };
      if (go.off !== undefined && !go.hit) hold();
    })));
    if (!still() && go.off === undefined && !go.hit) el.querySelector(".you")?.animate([{ boxShadow: "0 0 0 2px var(--focus)" }, { boxShadow: "0 0 0 2px var(--focus)", offset: 0.5 }, { boxShadow: "0 0 0 2px transparent" }], { duration: 1200 });
  });
  const calm = quiet(row, now), others = waitsFor(row);
  return (
    <div className="relative min-h-0 flex-1">
      {own && <Find list={list} drawn={drawn} box={box} inner={inner} earlier={earlier} onGo={(go) => { goTo(go); look(); }} />}
      <div
        ref={box}
        role="log"
        aria-label={t.conversation(row.name)}
        aria-busy={loading}
        tabIndex={0}
        className="talk scroller"
        onWheel={(e) => (touched(e), e.deltaY < 0 && !e.ctrlKey && !e.shiftKey && leave())}
        onKeyDown={(e) => (touched(e), e.target === e.currentTarget && (["ArrowUp", "PageUp", "Home"].includes(e.key) || (e.key === " " && e.shiftKey)) && leave())}
        // What you open stays where it is, also at the end of the chat: you are about to read it.
        onClick={(e) => (e.target as Element).closest("[aria-expanded=false]") && (stick.current = false)}
        onPointerDown={(e) => ((held.current = true), touched(e))}
        onScroll={(e) => {
          const el = e.currentTarget;
          // Only a person moving up leaves the end: text that arrives, or that turns out
          // shorter than was guessed, moves the page too.
          const byHand = held.current || e.timeStamp - hand.current < 1000, way = el.scrollTop - at.current, left = el.scrollHeight - el.scrollTop - el.clientHeight;
          at.current = el.scrollTop;
          if (byHand && way < 0 && (held.current || left >= 60)) stick.current = false;
          // Back at the end: somebody went down to it, or it is simply where the page stands.
          else if (left < 60 && (way > 0 || (!byHand && left < 2))) stick.current = true;
          setAway(!stick.current && left >= 60);
        }}
      >
        <div className="reel">
        <div ref={inner} className="inner">
          <div ref={top} />
          {loading && <Loading />}
          {earlier && from === 0 && <small className="mb-6 block text-center">{t.earlier(t.agents[row.agent])}</small>}
          {list.slice(from).map((b, i) => (<Fragment key={b.key}>
            {b.key === fresh && <div className="new-here" role="separator">{t.newHere}</div>}
            <div data-key={b.key} className={cn("turn", gap(b, list[from + i - 1]))}>{b.kind === "tools" ? <Tools tools={b.tools} /> : b.item.kind === "advice" ? <Advised item={b.item} now={now} /> : <Turn item={b.item} />}</div></Fragment>
          ))}
          {/* There from the moment you send; it opens and closes, so the chat above it moves and doesn't jump. */}
          <Opens>{(row.status === "working" || running || sent) && (
            <div className="now" role="status">
              <Dots still={!!calm} others={others > 0} shape={running || calm ? undefined : shape(row.name, now)} />
              {/* The word changes for the eye only: it isn't read out each time. */}
              {running ? <span className="cut">{t.running}</span> : calm ? <span className="cut" dir="auto">{calm === "step" ? t.quiet : t.stillAt(row.activity)}</span> : others ? <span className="cut">{t.waitsFor(others)}</span> : <Doing text={lively(row.status === "working" ? row.activity : "", row.name, row.status === "working" ? row.since_ms : sent ?? null, now)} said={(row.status === "working" && row.activity) || t.working} />}
              {/* One line, one size: what it does, for how long, how much. */}
              <span className="flex-none tabular-nums" aria-hidden>{[since(running ?? (row.status === "working" ? row.since_ms : sent) ?? null, now)].filter(Boolean).map((x) => ` · ${x}`)}{!!tokens && row.status === "working" && <> · <Counting to={tokens} /></>}</span>
            </div>
          )}</Opens>
        </div>
        </div>
        {/* Inside the part that scrolls, so the wheel works over it too. */}
        <Presence show={away}>{(state, ref) => (
          <div ref={ref} data-state={state} inert={state === "closed"} className="latest sticky bottom-5 flex h-0 items-end justify-center">
            <Button className="soft shadow-(--lifted)" onClick={() => ((stick.current = true), bottom(), focusChat())}><Icon i={ArrowDown02Icon} /> {t.latest}</Button>
          </div>
        )}</Presence>
      </div>
    </div>
  );
}

/** The shape of a chat, only if it takes longer than a moment. */
function Loading() {
  return (
    <div className="late flex flex-col gap-3.5" role="status" aria-label={t.loading}>
      {["w-full", "w-10/12", "w-11/12", "w-1/2"].map((w) => <span key={w} className={cn("bone", w)} />)}
    </div>
  );
}

/** The number goes up to what it is now. Claude Code says it after each step, so it comes in jumps; so many a frame, the eye sees it grow. */
function Counting({ to }: { to: number }) {
  const at = useRef(to), [shown, show] = useState(to);
  useEffect(() => {
    if (still() || to < at.current) return show((at.current = to));
    let frame = 0;
    const step = () => {
      show((at.current = Math.min(to, at.current + Math.max(1, Math.ceil((to - at.current) / 24)))));
      if (at.current < to) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [to]);
  return <span title={t.tokensHint}>{t.tokens(short(shown))}</span>;
}

const Doing = ({ text, said }: { text: string; said: string }) => text === said ? <span className="cut" dir="auto">{text}</span> : <><span key={text} className="cut verb" aria-hidden>{text}</span><span className="sr-only">{said}</span></>;

/** An answer in your own words: Gemini's "Write-in...". */
function OwnWords({ of, busy, label = t.yourAnswer, onSend }: { /** Kept under this name, like a message that isn't sent: another session in between must not lose it. */ of: string; busy: boolean; label?: string; onSend: (text: string | null) => void }) {
  const text = useDraft(of), setText = (to: string) => setDraft(of, to);
  const box = useRef<HTMLInputElement>(null);
  // You pressed "Write-in...": what comes next is typing.
  useEffect(() => box.current?.focus(), []);
  return (
    <form className="own-words" onSubmit={(e) => (e.preventDefault(), !busy && text.trim() && onSend(text))}>
      <input ref={box} dir="auto" className="field" aria-label={label} placeholder={label} value={text} readOnly={busy} onChange={(e) => setText(e.target.value)} />
      <Button type="submit" className="main" disabled={busy || !text.trim()}>{t.answerIt}</Button>
      <Button type="button" disabled={busy} onClick={() => onSend(null)}>{t.toChoices}</Button>
    </form>
  );
}

/** The agent's question, in the place where you write, with its own choices as buttons. */
export function Ask({ name, agent, question, items, locked, onError }: { name: string; agent: string; question: Question; items: Item[]; locked: boolean; onError: (e: string) => void }) {
  const [busy, setBusy] = useState(false);
  /** The choice you are writing in: Claude has fields among its choices. */
  const [field, setOwn] = useState<number | null>(null);
  // The next question can come before the effect below, with fewer choices.
  const own = field !== null && question.choices[field] && ownWords(question.choices[field].label) ? field : null;
  /** The one you answered last. The next can ask in the same words, about something else (two edits of one file). */
  const gave = useRef<Question | null>(null);
  const [again, setAgain] = useState(false);
  const shown = useRef(question);
  shown.current = question;
  useEffect(() => {
    const was = gave.current, alike = !!was && was !== question && was.text === question.text && was.choices.map((c) => c.label).join("\n") === question.choices.map((c) => c.label).join("\n");
    setAgain(alike);
    if (!alike) return (gave.current = null), setBusy(false);
    // Not at once: the second press of a double click would answer this one.
    const soon = setTimeout(() => setBusy(false), 600);
    return () => clearTimeout(soon);
  }, [question]);
  const giving = () => ((gave.current = question), setAgain(false), setBusy(true));
  // Taken, and the same question still stands: nothing else would say so, and its buttons would stay grey.
  const given = () => void setTimeout(() => shown.current === question && gave.current === question && (setAgain(true), setBusy(false)), 900);
  const failed = (e: unknown) => ((gave.current = null), onError(String(e)), setBusy(false));
  // Another question, not the same one with its pointer elsewhere. What you had begun to write is there when you open the field again: it
  // doesn't open by itself, or the next plan, which asks in the same words, would take the keyboard from the message box.
  const words = (i: number) => `${name} › ${question.text} › ${i}`;
  useEffect(() => setOwn(null), [question.text, question.choices.length]);
  const pick = (index: number) => {
    if (ownWords(question.choices[index]!.label)) return setOwn(index);
    giving();
    bridge.answer(name, question, index).then(() => (given(), question.choices.forEach((_, i) => draft(words(i)) && setDraft(words(i), "")))).catch(failed);
  };
  // Its number picks it, while you are in the conversation or in the question: from the message
  // box or from nowhere, a stray digit would approve something.
  const card = useRef<HTMLElement>(null);
  const read = useRef<HTMLHeadingElement>(null);
  const readAt = useRef(-Infinity);
  // In a low window the message box makes room for this, and the focus would be nowhere: then it comes here, one Tab
  // from the answers. A digit you were typing doesn't count yet: for that you have to be on something in it.
  useEffect(() => {
    const soon = setTimeout(() => {
      const on = document.activeElement;
      if (!on || on === document.body || !on.checkVisibility()) card.current?.focus();
      // You came here just now and have written nothing: then you came for this. On what it asks, not on an answer, so that
      // Enter approves nothing; its numbers count from there.
      else if (sinceOnward() < 1500 && on.matches(".composer textarea") && !(on as HTMLTextAreaElement).value) (readAt.current = performance.now()), read.current?.focus({ preventScroll: true });
    }, 50);
    return () => clearTimeout(soon);
  }, []);
  const now = useRef(pick);
  now.current = pick;
  useEffect(() => {
    if (locked || busy || own !== null) return;
    const key = (e: KeyboardEvent) => {
      const at = e.target as Element;
      // On its way out: it has been answered.
      if (!card.current || card.current.closest("[inert]")) return;
      if (e.repeat || (at === read.current && performance.now() - readAt.current < 400) || e.ctrlKey || e.altKey || e.metaKey || at === card.current || !(card.current.contains(at) || at.closest("[role=log]"))) return;
      const typed = pressed(e);
      const i = question.choices.findIndex((c) => /^\d$/.test(c.key) && c.key === typed);
      // Of a choice that is a field, the number would be written into it.
      if (i >= 0) (e.preventDefault(), now.current(i));
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [locked, busy, question, own]);
  const { title, kind, about } = asked(question.text);
  const run = useMemo(() => commandIn(about, items), [about, items]);
  // What it is for stands with its kind, so the box holds only what runs.
  const apart = run && run.rest.length <= 160;
  return (
    <section ref={card} dir="auto" tabIndex={-1} aria-label={t.needs(name)} className="ask scroller">
      {/* All of it in the direction of the question. */}
      <h2 ref={read} tabIndex={-1}>{run && /^Do you want to proceed\?$/.test(title) ? t.wantsToRun(name) : title || t.needsAnswer(agent)}</h2>
      {(kind || (apart && run.rest)) && <small className="[overflow-wrap:anywhere]">{[kind, apart && run.rest].filter(Boolean).join(" · ")}</small>}
      {about && (
        <div className="what" dir={run ? "ltr" : "auto"}>
          <pre tabIndex={0} className="scroller">{apart ? run.command : about}</pre>
          {run && <CopyButton text={() => run.command} label={t.copyCommand} />}
        </div>
      )}
      {again && <p role="status" className="mt-2">{t.asksAgain}</p>}
      {locked ? <p dir="auto" className="stands mt-4">{t.answerThere(name)}</p> : question.write ? <OwnWords key={question.anchor} of={words(-1)} busy={busy} onSend={(text) => (giving(), void bridge.answerText(name, question, text).then(() => (given(), setDraft(words(-1), ""))).catch(failed))} /> : own !== null ? (
        <OwnWords key={own} of={words(own)} busy={busy} label={question.choices[own]!.label.replace(/^\[ \] /, "")} onSend={(text) => (text === null ? (setOwn(null), requestAnimationFrame(() => card.current?.querySelectorAll<HTMLElement>(".choices button")[own]?.focus())) : (giving(), void bridge.answerText(name, question, text, own).then(() => (given(), setDraft(words(own), ""), setOwn(null))).catch(failed)))} />
      ) : (
        <div className="choices">
          {question.choices.map((c, i) => (
            <Button key={i} disabled={busy} className={cn(i === question.pointer && "main")} onClick={() => pick(i)}>
              {/^\d$/.test(c.key) && <kbd>{c.key}</kbd>}<span className="answer stands" dir="auto">{c.label}</span>{c.detail && !ownWords(c.label) && <small dir="auto">{c.detail}</small>}
            </Button>
          ))}
        </div>
      )}
    </section>
  );
}

/** What you sent while the agent works, until it reads it. */
export function Queue({ title, messages, wordless = 0, onNow }: { title: string; messages: string[]; wordless?: number; onNow?: () => void }) {
  return (
    <section className="queue" aria-label={title}>
      <header><small className="flex flex-1 items-center gap-2"><Dots />{title}</small>{onNow && <Button onClick={onNow}>{t.sendNow}<small><kbd dir="ltr">Ctrl+Enter</kbd></small></Button>}</header>
      <ul className="scroller">{messages.map((m, i) => <li key={i} dir="auto">{m}</li>)}{wordless > 0 && <li key="wordless" className="text-dim">{t.wordless(wordless)}</li>}</ul>
    </section>
  );
}

/** Something did not work: what, and it goes away only when you say so. */
export const Problem = ({ onClose, children }: { onClose: () => void; children: string }) => (
  <div role="alert" className="strip bad">
    <Icon i={Alert02Icon} />
    <span dir="auto" className="min-w-0 flex-1 select-text [overflow-wrap:anywhere]">{children}</span>
    <Button onClick={onClose}>{t.dismiss}</Button>
  </div>
);
