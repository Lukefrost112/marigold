import { Mic01Icon } from "@hugeicons/core-free-icons";
import { useEffect, useRef, type KeyboardEvent } from "react";
import { setDraft } from "./drafts";
import { clearVoiceError, done, talk, talkingTo, useVoice, voice, voiceBox, wasClicked } from "./voice";
import { useSetup } from "./first";
import { t } from "./words";
import { Opens } from "./motion";
import { Dots, Icon } from "./ui";

/** Space held this long is talking; let go before that, it is a space. Our own clock: when a held key begins to repeat is a
 *  setting of Windows, anything from a quarter of a second to a whole one. */
const HOLD = 400;

/** Hold Space in a text box to talk. The space is typed at once, as always, and taken back when it turns out to be a hold.
 *  Give the box `ref`, and `down` and `up` for its keys; `down` says whether it took the key. */
export function useHoldToTalk(to: string, on: boolean) {
  const wait = useRef<ReturnType<typeof setTimeout> | null>(null);
  const holding = useRef(false);
  const drop = () => (wait.current !== null && clearTimeout(wait.current), (wait.current = null));
  const end = (keep: boolean) => {
    drop();
    if (holding.current) void done(keep);
    holding.current = false;
  };
  // Another window, or another session: the key is let go where this can't hear it. What was said is written down.
  useEffect(() => {
    const away = () => end(true);
    window.addEventListener("blur", away);
    return () => (window.removeEventListener("blur", away), away());
  }, [to]);
  const down = (e: KeyboardEvent<HTMLTextAreaElement>): boolean => {
    const v = voice();
    if (e.key === "Escape" && v.kind === "listening" && v.to === to) {
      e.preventDefault();
      e.stopPropagation();
      holding.current ? end(false) : void done(false);
      return true;
    }
    // Clicked, with the caret still in the box: Enter ends the talking. Sending is a second Enter, once you've read it.
    if (e.key === "Enter" && talkingTo(v, to)) return e.preventDefault(), void done(true), true;
    if (e.key !== " " || !on || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || e.nativeEvent.isComposing) return drop(), false;
    if (e.repeat || holding.current) {
      if (wait.current === null && !holding.current) return false;
      e.preventDefault();
      return true;
    }
    const el = e.currentTarget, was = el.value, [a, b] = [el.selectionStart, el.selectionEnd];
    drop();
    wait.current = setTimeout(() => {
      wait.current = null;
      if (["listening", "writing"].includes(voice().kind)) return;
      if (el.value === `${was.slice(0, a)} ${was.slice(b)}`) (setDraft(to, was), requestAnimationFrame(() => el.setSelectionRange(a, b)));
      holding.current = true;
      talk("hold", to, [a, b]);
    }, HOLD);
    return false;
  };
  const up = (e: KeyboardEvent) => e.key === " " && end(true);
  const box = useRef<((el: HTMLTextAreaElement | null) => void) | null>(null);
  useEffect(() => () => box.current?.(null), [to]);
  const ref = (el: HTMLTextAreaElement | null): void => {
    if (el) (box.current = voiceBox(to))(el);
  };
  return { down, up, ref };
}

/** Hold to talk; or click, and click again when done. Keys: Enter or Space starts and stops.
 *  Listening, it shows how loud you are instead of the microphone. */
export function Mic({ to, disabled, how }: { to: string; disabled: boolean; how: string }) {
  const v = useVoice();
  const pressed = useRef(0);
  const on = v.kind === "listening" && v.to === to;
  if (!useSetup()?.voice) return null;
  return (
    <button
      type="button"
      className="mic"
      aria-pressed={on}
      aria-label={on ? t.stopTalking : t.talk}
      title={on ? t.stopTalking : how}
      disabled={disabled || v.kind === "writing" || (v.kind === "listening" && !on)}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault(); // the caret stays where you type
        e.currentTarget.setPointerCapture(e.pointerId);
        if (on) return void done(true);
        pressed.current = Date.now();
        talk("hold", to);
      }}
      onPointerUp={() => {
        if (!pressed.current) return;
        const held = Date.now() - pressed.current >= 300;
        pressed.current = 0;
        // A click leaves it listening until the next one; a hold ends when you let go.
        if (held) void done(true);
        else if (voice().kind === "listening") wasClicked();
      }}
      onClick={(e) => {
        if (e.detail !== 0) return; // the pointer did it already
        if (on) void done(true);
        else talk("click", to);
      }}
    >
      {on ? <Meter level={v.level} /> : <Icon i={Mic01Icon} />}
    </button>
  );
}

/** Five bars, taller the louder you are. */
const Meter = ({ level }: { level: number }) => (
  <span className="meter" aria-hidden>
    {[0.55, 0.8, 1, 0.8, 0.55].map((k, i) => <i key={i} style={{ height: `${Math.round(4 + 16 * Math.min(1, level * k * 1.3))}px` }} />)}
  </span>
);

/** What the talking is at, in the box itself. */
export function Heard({ to }: { to: string }) {
  const v = useVoice();
  const mine = v.kind !== "idle" && v.to === to;
  return (
    <Opens>{mine && (
      <small className="says heard" role="status" data-bad={v.kind === "error" || undefined}>
        {v.kind === "listening" ? (v.warming ? t.listeningWarming : v.how === "hold" ? t.listeningHold : t.listeningClickHere)
          : v.kind === "writing" ? <><Dots />{v.warming ? t.warming : t.writing}</>
          : <><span className="min-w-0 flex-1">{v.text}</span><button type="button" className="link" onClick={clearVoiceError}>{t.dismiss}</button></>}
      </small>
    )}</Opens>
  );
}
