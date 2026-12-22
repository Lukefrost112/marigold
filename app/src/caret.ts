import { still } from "./motion";

/** The line where you type. Windows' own can't glide or fade, so this draws one over it, in every text box: it slides to where you
 *  type next and breathes when you rest. The box keeps its own caret (in the same colour) until this one stands in its place, and
 *  gets it back when it can't: Windows' animations are off, forced colours, or letters being composed. */

type Box = HTMLTextAreaElement | HTMLInputElement;
const isBox = (e: unknown): e is Box => e instanceof HTMLTextAreaElement || (e instanceof HTMLInputElement && ["text", "search"].includes(e.type));

/** What decides where a letter stands. */
const COPIED = ["fontFamily", "fontSize", "fontWeight", "fontStyle", "fontStretch", "fontVariantLigatures", "fontFeatureSettings", "fontVariationSettings", "fontKerning", "letterSpacing", "wordSpacing", "lineHeight", "textIndent", "textAlign", "textTransform", "direction", "unicodeBidi", "tabSize", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "wordBreak", "overflowWrap", "lineBreak"] as const;

export function drawCaret() {
  const line = document.createElement("i");
  line.className = "caret";
  line.setAttribute("aria-hidden", "true");
  // The same text in the same shape, out of sight: a text box doesn't tell where its letters are.
  const twin = document.createElement("div");
  twin.setAttribute("aria-hidden", "true");
  twin.style.cssText = "position:fixed;top:0;left:0;visibility:hidden;pointer-events:none;box-sizing:border-box;contain:layout style;";
  const words = twin.appendChild(document.createTextNode(""));
  let box: Box | null = null, composing = false, frame = 0, rest = 0, until = 0;
  let was = { x: NaN, y: NaN, h: 0, text: "", at: -1 };

  const own = () => {
    line.remove();
    box?.removeAttribute("data-caret");
    was = { x: NaN, y: NaN, h: 0, text: "", at: -1 };
  };

  const place = () => {
    cancelAnimationFrame(frame);
    frame = 0;
    const b = box;
    if (!b) return;
    const at = b.selectionStart, under = b.offsetParent;
    if (!b.isConnected || !under || !b.parentElement || at === null || at !== b.selectionEnd || b.readOnly || b.disabled || composing || still() || matchMedia("(forced-colors: active)").matches) return own();
    const css = getComputedStyle(b), many = b instanceof HTMLTextAreaElement;
    for (const k of COPIED) if (twin.style[k] !== css[k]) twin.style[k] = css[k];
    const edges = parseFloat(css.borderLeftWidth) + parseFloat(css.borderRightWidth);
    const bar = Math.max(0, b.offsetWidth - b.clientWidth - Math.round(edges));
    twin.style.whiteSpace = many ? "pre-wrap" : "pre";
    twin.style.width = `${parseFloat(css.width) + (css.boxSizing === "border-box" ? 0 : parseFloat(css.paddingLeft) + parseFloat(css.paddingRight)) - edges - bar}px`;
    // Something has to stand where a line is empty, or there is no line to measure.
    const v = b.value, text = at === v.length || v[at] === "\n" ? `${v.slice(0, at)}\u200b${v.slice(at)}` : v;
    if (words.data !== text) words.data = text;
    if (!twin.isConnected) document.body.append(twin);
    const spot = document.createRange();
    spot.setStart(words, at);
    const r = spot.getBoundingClientRect(), t = twin.getBoundingClientRect();
    if (!r.height) return own();
    const inside = r.left - t.left - b.scrollLeft, down = many ? r.top - t.top - b.scrollTop : (b.clientHeight - r.height) / 2;
    if (down + r.height < 2 || down > b.clientHeight - 2) {
      // Scrolled away: the box's own is away too.
      line.remove();
      was.x = NaN;
      return b.setAttribute("data-caret", "");
    }
    const px = (n: number) => Math.round(n * devicePixelRatio) / devicePixelRatio;
    const x = px(b.offsetLeft + b.clientLeft + Math.min(Math.max(inside, 0), b.clientWidth - 2)), top = Math.max(down, 0);
    // Half scrolled away: only the half in the box.
    const y = px(b.offsetTop + b.clientTop + top), h = px(Math.min(down + r.height, b.clientHeight) - top);
    const typed = v !== was.text || at !== was.at;
    if (line.parentElement !== b.parentElement) (b.parentElement.append(line), (was.x = NaN));
    if (x === was.x && y === was.y && h === was.h && !typed) return;
    // It glides when you type or move it. When the box itself moves or scrolls, it goes with it;
    // a box that grows for a new line does both at once.
    if (typed) until = performance.now() + 90;
    line.toggleAttribute("data-glides", !Number.isNaN(was.x) && performance.now() <= until);
    line.style.height = `${h}px`;
    line.style.transform = `translate(${x}px, ${y}px)`;
    was = { x, y, h, text: v, at };
    if (!b.hasAttribute("data-caret")) b.setAttribute("data-caret", "");
    // Whole while you type, and it starts to breathe when you rest. After a minute it stands still, and costs nothing.
    for (const a of line.getAnimations()) if (!(a instanceof CSSTransition)) a.currentTime = 0;
    line.removeAttribute("data-rests");
    clearTimeout(rest);
    rest = window.setTimeout(() => line.setAttribute("data-rests", ""), 60_000);
  };
  const soon = () => void (box && (frame ||= requestAnimationFrame(place)));

  const sizes = new ResizeObserver(place);
  // What nobody typed (dictation, a draft that was sent, another session): React writes it into the element as well.
  const writes = new MutationObserver(soon);
  const leave = () => {
    if (!box) return;
    own();
    twin.remove();
    words.data = ""; // what you wrote doesn't stay behind
    clearTimeout(rest);
    sizes.disconnect();
    writes.disconnect();
    box = null;
    composing = false;
  };
  const enter = (e: EventTarget | null) => {
    if (e === box) return soon();
    leave();
    if (!isBox(e)) return;
    box = e;
    for (const el of new Set([e, e.parentElement, e.offsetParent])) if (el) sizes.observe(el);
    writes.observe(e, { attributes: true, childList: true, characterData: true, subtree: true });
    soon();
  };
  document.addEventListener("focusin", (e) => enter(e.target));
  document.addEventListener("focusout", leave);
  document.addEventListener("selectionchange", soon);
  document.addEventListener("input", soon);
  document.addEventListener("scroll", soon, true);
  document.addEventListener("compositionstart", () => ((composing = true), place()));
  document.addEventListener("compositionend", () => ((composing = false), soon()));
  document.fonts.addEventListener("loadingdone", soon);
  if (document.hasFocus()) enter(document.activeElement);
}
