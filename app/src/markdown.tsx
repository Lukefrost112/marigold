import { Copy01Icon, Tick02Icon } from "@hugeicons/core-free-icons";
import { createContext, memo, useContext, useEffect, useRef, useState, type ReactElement, type ReactNode } from "react";
import ReactMarkdown, { type Components, type Options } from "react-markdown";
import rehypeHighlight from "rehype-highlight";
import remarkGfm from "remark-gfm";
import { bridge } from "./bridge";
import { t } from "./words";
import { looksLikeFile } from "./logic";
import { Swap } from "./motion";
import { Boundary, cn, Icon } from "./ui";

/** What a link or a file name in a text can do. */
export const Open = createContext<{ file: (path: string) => void; known: ReadonlySet<string>; error: (e: string) => void }>({ file: () => {}, known: new Set(), error: () => {} });

export function CopyButton({ text, label = t.copy, className }: { text: () => string; label?: string; className?: string }) {
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const t = setTimeout(() => setDone(false), 1500);
    return () => clearTimeout(t);
  }, [done]);
  return (
    <button type="button" aria-label={done ? t.copied : label} title={label} className={cn("btn round small", className)} onClick={() => void navigator.clipboard.writeText(text()).then(() => setDone(true), () => {})}>
      <Swap id={done ? "done" : "copy"}><Icon i={done ? Tick02Icon : Copy01Icon} size={16} /></Swap>
    </button>
  );
}

function Code({ children }: { children: ReactNode }) {
  const ref = useRef<HTMLPreElement>(null);
  return (
    <div dir="ltr" className="block">
      <pre ref={ref} tabIndex={0} className="scroller">{children}</pre>
      <CopyButton className="copy" label={t.copyCode} text={() => ref.current?.textContent?.trimEnd() ?? ""} />
    </div>
  );
}

/** Each block finds its own direction: one Arabic line must not turn the rest around. */
interface Node { children?: Node[]; properties?: Record<string, unknown> }
const directions = () => (tree: Node) => {
  for (const n of tree.children ?? []) if (n.properties) n.properties.dir = "auto";
};

/** Thousands of quotes inside each other crash the browser's layout. No person writes that. */
const notTooDeep = () => (tree: Node) => {
  let level: Node[] = [tree];
  for (let depth = 0; level.length; depth++) {
    if (depth > 150) throw new Error("nested too deeply");
    level = level.flatMap((n) => n.children ?? []);
  }
};

const folder = (path: string) => path.slice(0, path.lastIndexOf("/") + 1);

/** `from`: the file this text is, so its relative links work. */
/** `typed`: by a person, in the message box. */
export const Markdown = memo(function Markdown({ text, from, typed }: { text: string; from?: string; typed?: boolean }) {
  return <Boundary of={text} fallback={<p dir="auto" className="whitespace-pre-wrap select-text [overflow-wrap:anywhere]">{text}</p>}><Formatted text={text} from={from} typed={typed} /></Boundary>;
});

const From = createContext<string | undefined>(undefined);

function useFollow() {
  const open = useContext(Open), from = useContext(From);
  return (href: string) => {
    if (/^(https?|mailto):/i.test(href)) return void bridge.openLink(href).catch((e) => open.error(String(e)));
    if (href.startsWith("#")) return;
    let path = href.replace(/^file:\/\//, "");
    try {
      path = decodeURIComponent(path);
    } catch { /* a lone % in a file name */ }
    open.file(from && !/^[~/]/.test(path) ? folder(from) + path : path);
  };
}
// These look at what is around them by themselves. So a new file in the chat changes them, and not the whole text.
function Link({ href, children }: { href?: string; children?: ReactNode }) {
  const follow = useFollow();
  return <a href={href} title={href} onClick={(e) => (e.preventDefault(), href && follow(href))} onAuxClick={(e) => e.preventDefault()}>{children}</a>;
}
function Inline({ className, children }: { className?: string; children?: ReactNode }) {
  const { known } = useContext(Open), follow = useFollow();
  const plain = typeof children === "string" && !className && !children.includes("\n") ? children : null;
  if (plain === null || !looksLikeFile(plain, known)) return <code dir="ltr" className={className}>{children}</code>;
  return <button type="button" className="file-link" title={t.showBeside} onClick={() => follow(plain)}><code dir="ltr">{plain}</code></button>;
}
const PARTS: Components = {
  a: Link,
  // A picture in a reply would load from the web: show where it points instead.
  img: ({ src, alt }) => <span className="text-dim">[{alt || t.picture}: {String(src ?? "")}]</span>,
  code: Inline,
  pre: ({ children }) => <Code>{children}</Code>,
  table: ({ children }) => <div dir="auto" className="scroller overflow-x-auto" tabIndex={0}><table>{children}</table></div>,
};
/** What a person types, or pastes from a terminal, means what it looks like: each line stays a line, <div> is seen, C:\_x keeps its
 *  backslash, a line of --- under a text doesn't turn it into a heading, and four spaces don't make it code. */
function asTyped(this: { data: () => object }) {
  const data = this.data() as { micromarkExtensions?: object[] };
  (data.micromarkExtensions ??= []).push({ disable: { null: ["setextUnderline", "codeIndented", "htmlFlow", "htmlText", "characterEscape", "characterReference", "hardBreakEscape"] } });
  return (tree: Said) => lines(tree);
}
/** Markdown drops the space a line begins with. In what you typed or pasted it means something (a stack trace, a tree), so it is kept;
 *  in a list it is what makes the list, and in a block of code it is there anyway. */
export function indented(text: string): string {
  let code = false, list = false;
  return text.split("\n").map((l) => {
    const fence = /^\s*(```|~~~)/.test(l);
    if (fence) code = !code;
    if (fence || code) return l;
    if (/^\s*([-*+]|\d+[.)])\s/.test(l)) list = true;
    else if (/^\S/.test(l)) list = false;
    return list ? l : l.replace(/^[ \t]+/, (s) => s.replaceAll("\t", "    ").replaceAll(" ", "\u00a0"));
  }).join("\n");
}
interface Said { type: string; value?: string; children?: Said[] }
function lines(n: Said) {
  n.children = n.children?.flatMap((c) => c.type !== "text" ? (lines(c), [c]) : c.value!.split("\n").flatMap((value, i): Said[] => [...(i ? [{ type: "break" }] : []), { type: "text", value }]));
}
const REMARK = [remarkGfm], TYPED: Options["remarkPlugins"] = [[remarkGfm, { singleTilde: false }], asTyped];
const REHYPE: Options["rehypePlugins"] = [notTooDeep, [rehypeHighlight, { detect: false }], directions];
// Keep file:// and C:\ links: they open beside the chat, never as a page.
const link = (u: string) => (/^(javascript|vbscript|data):/i.test(u.trim()) ? "" : u);

/** Reading a text takes most of the time of drawing it, so what came out is kept: a chat you go back to is not read again. */
const KEPT = 400;
const done = new Map<string, ReactElement>();
function formatted(text: string, typed = false): ReactElement {
  const key = typed ? `\0${text}` : text, had = done.get(key);
  const it = had ?? ReactMarkdown({ children: typed ? indented(text) : text, remarkPlugins: typed ? TYPED : REMARK, rehypePlugins: REHYPE, urlTransform: link, components: PARTS });
  done.delete(key);
  // A file shown beside the chat can be a megabyte: that one isn't worth the room.
  if (text.length < 50_000) done.set(key, it);
  if (done.size > KEPT) done.delete(done.keys().next().value!);
  return it;
}

const Formatted = ({ text, from, typed }: { text: string; from?: string; typed?: boolean }) => <From.Provider value={from}><div className="prose">{formatted(text, typed)}</div></From.Provider>;
