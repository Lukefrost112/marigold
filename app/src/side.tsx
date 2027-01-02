import { ArrowDown01Icon, BrowserIcon, Cancel01Icon, Download01Icon, File01Icon, FileEditIcon, Image01Icon, LinkSquare02Icon, Pdf01Icon, SourceCodeIcon, ViewIcon } from "@hugeicons/core-free-icons";
import type { IconSvgElement } from "@hugeicons/react";
import hljs from "highlight.js/lib/common";
import { DropdownMenu } from "radix-ui";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { bridge } from "./bridge";
import { isGuest } from "./remote";
import { t } from "./words";
import { Markdown } from "./markdown";
import { baseName, fileKind, middles, parts, shortPath, type Change, type Line } from "./logic";
import type { FileKind, Output, Shown } from "./types";
import { Boundary, Button, cn, Icon, IconButton } from "./ui";

export const FILE_ICON: Record<FileKind, IconSvgElement> = { page: BrowserIcon, markdown: File01Icon, image: Image01Icon, pdf: Pdf01Icon, text: SourceCodeIcon, other: File01Icon };

/** Above this, colouring the code would hold up the window. */
const COLOUR = 200_000;

/** As HTML. highlight.js escapes the text; only its own spans are markup. */
export const coloured = (text: string, lang: string): string | null => (text.length < COLOUR && hljs.getLanguage(lang) ? hljs.highlight(text, { language: lang, ignoreIllegals: true }).value : null);

function Source({ name, text, cut }: { name: string; text: string; cut: boolean }) {
  const html = useMemo(() => coloured(text, name.split(".").pop()!.toLowerCase()), [name, text]);
  const lines = useMemo(() => Array.from({ length: text.split("\n").length - (text.endsWith("\n") ? 1 : 0) || 1 }, (_, i) => i + 1).join("\n"), [text]);
  return (
    <div className="scroller h-full overflow-auto" tabIndex={0} role="region" dir="ltr" aria-label={t.codeOf(name)}>
      <div className="code flex min-w-max">
        <pre aria-hidden className="sticky left-0 bg-panel pt-2 pr-4 pb-4 pl-6 text-right text-dim select-none">{lines}</pre>
        {html === null ? <pre className="pt-2 pr-6 pb-4 select-text">{text}</pre> : <pre className="pt-2 pr-6 pb-4 select-text" dangerouslySetInnerHTML={{ __html: html }} />}
      </div>
      {cut && <small dir="auto" className="block px-6 pb-4">{t.firstMegabyte}</small>}
    </div>
  );
}

/** So many lines of one edit are drawn; the file itself has the rest. */
const MOST = 300;

/** Changed lines, with a sign as well as a colour. */
export function Lines({ lines, cut }: { lines: Line[]; cut: boolean }) {
  const mids = useMemo(() => middles(lines), [lines]);
  return (
    <div className="lines" dir="ltr">
      {lines.slice(0, MOST).map((l, i) => { const m = mids[i]; return <div key={i} data-sign={l.sign}><i>{l.sign}</i>{m && m[1] > m[0] ? <span>{l.text.slice(0, m[0])}<mark>{l.text.slice(...m)}</mark>{l.text.slice(m[1])}</span> : l.text || " "}</div>; })}
      {(cut || lines.length > MOST) && <div><i /><bdi>{t.moreInFile}</bdi></div>}
    </div>
  );
}

/** Every edit Claude made in this conversation, file by file. Each view says how many files it has: the heading counts them all, and once said 2 over a list of one. */
function Changes({ list: all, lately, onFile }: { list: Change[]; lately: Change[]; onFile: (path: string) => void }) {
  // What it just did, when it did something; what you chose stays while this is open.
  const [chosen, choose] = useState<boolean | null>(null);
  const last = chosen ?? lately.length > 0;
  const list = last ? lately : all;
  return (
    <div className="flex h-full flex-col">
    {all.length > 0 && <div role="group" aria-label={t.view} className="which">{([[true, t.changesLately], [false, t.changesAll]] as const).map(([is, name]) => <Button key={name} aria-pressed={last === is} onClick={() => choose(is)}>{name}<small className="tabular-nums">{(is ? lately : all).length}</small></Button>)}</div>}
    <div className="scroller min-h-0 flex-1 overflow-auto pb-2" tabIndex={0} role="region" aria-label={t.changedFiles}>
      {list.length === 0 && <p className="px-6 py-2 text-dim">{t.noChanges}</p>}
      {list.map((c) => (
        <section key={c.path} className="changed">
          <header className="sticky start-0">
            <button type="button" className="link cut" dir="ltr" title={shortPath(c.path)} onClick={() => onFile(c.path)}>{baseName(c.path)}</button>
            <small dir="ltr" className="tabular-nums">+{c.add} −{c.del}</small>
          </header>
          {c.edits.map((e, i) => e.lines.length > 0 ? <Lines key={i} lines={e.lines} cut={e.cut} /> : <small key={i} className="block px-6 pb-3">{t.notByLine}</small>)}
        </section>
      ))}
    </div>
    </div>
  );
}

/** Each page gets the next origin, so one that hangs can't hold up the next. */
let opened = 0;

function Page({ shown, onKey, onError }: { shown: Shown; onKey: (key: string) => void; onError: (e: string) => void }) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [n] = useState(() => opened++);
  // What it read could be in the address of a link, so you see the address first.
  const [ask, setAsk] = useState<string | null>(null);
  const no = useRef<HTMLButtonElement>(null);
  useEffect(() => void (ask && no.current?.focus()), [ask]);
  const answered = () => (setAsk(null), frame.current?.focus()); // back to where you were reading
  const last = useRef(-1000);
  useEffect(() => {
    const hear = (e: MessageEvent) => {
      if (e.source !== frame.current?.contentWindow || typeof e.data !== "object" || !e.data) return;
      // A page can send this by itself: only while the person is using it, and one link at a time.
      if (!navigator.userActivation.isActive || document.activeElement !== frame.current) return;
      if (e.data.marigold === "link" && e.timeStamp - last.current > 1000) {
        last.current = e.timeStamp;
        if (/^https?:\/\//i.test(String(e.data.url))) setAsk(String(e.data.url));
      }
      if (e.data.marigold === "key") onKey(String(e.data.key));
    };
    window.addEventListener("message", hear);
    return () => window.removeEventListener("message", hear);
  }, [onKey]);
  // No allow-same-origin: it can't reach this window, its storage or the other files' pages.
  return (
    <div className="flex h-full flex-col">
      <iframe ref={frame} title={shown.name} sandbox="allow-scripts allow-forms" src={`${bridge.servedUrl(shown.served!, n)}?${shown.stamp}`} className="min-h-0 w-full flex-1 bg-white" />
      {ask && (
        <div role="group" aria-label={t.openLink} className="strip enter" onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), answered())}>
          <div className="min-w-0 flex-1">
            <small className="block">{t.openLinkAsk}</small>
            <p dir="ltr" className="scroller max-h-16 overflow-y-auto select-text [overflow-wrap:anywhere]">{ask}</p>
          </div>
          <Button ref={no} onClick={answered}>{t.cancel}</Button>
          <Button className="soft" onClick={() => (answered(), void bridge.openLink(ask).catch((x) => onError(String(x))))}>{t.open}</Button>
        </div>
      )}
    </div>
  );
}

/** The most that is laid out as a document; "Code" has the rest. */
const LAID_OUT = 150_000;

function Document({ shown }: { shown: Shown }) {
  const all = shown.text ?? "";
  // One line longer than this is no document.
  const odd = useMemo(() => all.split("\n").some((l) => l.length > 20_000), [all]);
  const list = useMemo(() => parts(all.slice(0, LAID_OUT)), [all]);
  if (odd) return <Source name={shown.name} text={all} cut={shown.cut} />;
  return (
    <div className="scroller h-full overflow-auto px-6 pt-2 pb-6" tabIndex={0} role="region" aria-label={shown.name}>
      <div className="mx-auto flex max-w-[700px] flex-col gap-4">
        {list.map((p, i) => <Markdown key={i} text={p} from={shown.path} />)}
        {all.length > LAID_OUT && <small>{t.longDocument}</small>}
      </div>
    </div>
  );
}

function Body({ shown, source, onKey, onError }: { shown: Shown; source: boolean; onKey: (key: string) => void; onError: (e: string) => void }) {
  if (shown.text !== null && (source || shown.kind === "text")) return <Source name={shown.name} text={shown.text} cut={shown.cut} />;
  if (shown.kind === "page") return <Page key={shown.path} shown={shown} onKey={onKey} onError={onError} />;
  if (shown.kind === "markdown") return <Document shown={shown} />;
  if (shown.kind === "image") {
    return (
      <div className="scroller grid h-full place-items-center overflow-auto p-4">
        <img key={shown.stamp} src={`${bridge.servedUrl(shown.served!)}?${shown.stamp}`} alt={shown.name} className="checker max-h-full max-w-full rounded-xl object-contain" />
      </div>
    );
  }
  if (shown.kind === "pdf") return <iframe title={shown.name} src={`${bridge.servedUrl(shown.served!)}?${shown.stamp}`} className="h-full w-full bg-white" />;
  return <Nothing title={t.noPreview} path={shown.path} />;
}

function Nothing({ title, path, url }: { title: string; path?: string; url?: string | null }) {
  return (
    <div className="grid h-full place-items-center p-8 text-center">
      <div className="max-w-sm">
        <p dir="auto" className="text-balance [overflow-wrap:anywhere]">{title}</p>
        {path && <small dir="ltr" className="mt-1 block [overflow-wrap:anywhere]">{shortPath(path)}</small>}
        {url && <Button className="soft mt-4" onClick={() => void bridge.openLink(url)}><Icon i={LinkSquare02Icon} /> {t.openClaude}</Button>}
      </div>
    </div>
  );
}

/** One file, or every change Claude made in this conversation. */
export type View = Output | "changes";
interface SideProps { now: View; cwd: string; made: Output[]; files: Output[]; changes: Change[]; /** Those since your last message. */ lately?: Change[]; onPick: (o: View) => void; onClose: () => void; onKey: (key: string) => void; onError: (e: string) => void }

/** The panel beside the chat: a file or artifact kept up to date while it is open, or the changes. */
export function Side({ now, cwd, made, files, changes, lately = [], onPick, onClose, onKey, onError }: SideProps) {
  const title = now === "changes" ? t.filesChanged(changes.length) : now.title;
  const menu = (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger className="pick" aria-label={t.another(title)}><span className="cut" dir="auto">{title}</span><Icon i={ArrowDown01Icon} size={16} /></DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content align="start" sideOffset={4} className="menu grows scroller z-50 max-h-[min(420px,var(--radix-dropdown-menu-content-available-height))] w-72 overflow-y-auto">
          {changes.length > 0 && <DropdownMenu.Item className={cn("menu-item", now === "changes" && "font-semibold")} onSelect={() => onPick("changes")}><Icon i={FileEditIcon} />{t.allChanges}</DropdownMenu.Item>}
          {([[t.artifacts, made], [t.changedFiles, files]] as const).map(([title, list]) => list.length > 0 && (
            <DropdownMenu.Group key={title}>
              <DropdownMenu.Label className="menu-label">{title}</DropdownMenu.Label>
              {list.slice(0, 40).map((o) => (
                <DropdownMenu.Item key={o.path} onSelect={() => onPick(o)} className={cn("menu-item", now !== "changes" && o.path === now.path && "font-semibold")}>
                  <Icon i={FILE_ICON[fileKind(o.path)]} /><span className="cut" dir="auto" title={shortPath(o.path)}>{o.title}</span>
                </DropdownMenu.Item>
              ))}
            </DropdownMenu.Group>
          ))}
          {made.length + files.length === 0 && <p className="px-3 py-2 text-dim">{t.noFiles}</p>}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
  const close = <IconButton label={t.close} i={Cancel01Icon} onClick={onClose} />;
  return (
    <section aria-label={t.beside} className="pane h-full">
      {now === "changes" ? (
        <>
          <header>{menu}<span className="flex-1" />{close}</header>
          <div className="min-h-0 flex-1"><Changes list={changes} lately={lately} onFile={(path) => onPick([...made, ...files].find((o) => o.path === path) ?? { path, title: baseName(path), url: null, made: false })} /></div>
        </>
      ) : <FileView key={now.path} now={now} cwd={cwd} menu={menu} close={close} onKey={onKey} onError={onError} />}
    </section>
  );
}

function FileView({ now, cwd, menu, close, onKey, onError }: { now: Output; cwd: string; menu: ReactNode; close: ReactNode; onKey: (key: string) => void; onError: (e: string) => void }) {
  const [shown, setShown] = useState<Shown | null>(null);
  const [gone, setGone] = useState<string | null>(null);
  const [source, setSource] = useState(false);
  useEffect(() => {
    let live = true;
    let timer = 0;
    let have: string | null | undefined; // its stamp when it was last read
    let tried: string | null | undefined; // and when that last failed
    let pause = 2500;
    let again = 0;
    let path = now.path;
    setShown(null);
    setGone(null);
    setSource(false);
    const load = async () => {
      const first = have === undefined;
      const stamp = first ? undefined : await bridge.fileStamp(path).catch(() => null);
      // Read it again only when it has changed or has come back. One that could not be read
      // (another program has it) gets another try, later each time: a pipe never answers.
      if (first || (stamp !== have && (stamp !== tried || (stamp !== null && Date.now() > again)))) {
        try {
          const s = await bridge.showFile(now.path, cwd);
          (have = s.stamp), (path = s.path), (pause = 2500);
          if (live) (setShown(s), setGone(null));
        } catch (e) {
          have = "";
          tried = stamp;
          pause = Math.min(pause * 2, 60_000);
          again = Date.now() + pause;
          if (live) (setShown(null), setGone(String(e)));
        }
      }
      if (live) timer = window.setTimeout(load, 1200);
    };
    void load();
    return () => ((live = false), clearTimeout(timer));
  }, [now.path, cwd]);
  const both = shown !== null && shown.text !== null && shown.kind !== "text";
  const outside = () => void (now.url ? bridge.openLink(now.url) : bridge.openOutside(shown?.path ?? now.path)).catch((e) => onError(String(e)));
  return (
    <>
      <header>
        {menu}
        <span className="flex-1" />
        {both && (
          <div role="group" aria-label={t.view} className="flex">
            {([[false, t.preview, ViewIcon], [true, t.code, SourceCodeIcon]] as const).map(([s, label, i]) => <IconButton key={label} label={label} i={i} aria-pressed={source === s} onClick={() => setSource(s)} />)}
          </div>
        )}
        <IconButton label={now.url ? t.openClaude : isGuest() ? t.saveFile : t.openProgram} i={isGuest() ? Download01Icon : LinkSquare02Icon} onClick={outside} />
        {close}
      </header>
      <div className="min-h-0 flex-1">
        {gone ? <Nothing title={gone.includes("not there any more") ? t.fileGone(baseName(now.path)) : gone} path={now.path} url={now.url} /> : shown && <Boundary of={shown} fallback={<Nothing title={t.fileNotDrawn} path={now.path} />}><Body shown={shown} source={source} onKey={onKey} onError={onError} /></Boundary>}
      </div>
    </>
  );
}
