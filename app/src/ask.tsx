import { Dialog } from "radix-ui";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { bridge } from "./bridge";
import { t } from "./words";
import type { AskPlan, Row } from "./types";
import { useBack } from "./motion";
import { Button } from "./ui";

/** Its running sessions first; else a new one. */
const first = (p: AskPlan, agent: string) => p.choices.find((c) => c.agent === agent)?.targets[0]?.name ?? null;

/** Ask another agent (a second opinion): any of the others that is here. The question goes through the hub, marked as from this window; the last reply is quoted as another agent's output. */
export function AskDialog({ open, row, onOpen, onClose }: { open: boolean; row: Row; onOpen: (name: string) => void; onClose: () => void }) {
  const [plan, setPlan] = useState<AskPlan | null | undefined>(undefined);
  const [who, setWho] = useState("");
  const [to, setTo] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<{ name: string; said: string } | null>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    bridge.askPlan(row.name).then((p) => (setPlan(p), p && (setWho(p.agent), setTo(first(p, p.agent)), setText(p.text))), (e) => (setPlan(null), setError(String(e))));
  }, [row.name]);
  // The question goes on the empty first line, above the quoted reply.
  useLayoutEffect(() => {
    if (plan && box.current) (box.current.focus(), box.current.setSelectionRange(0, 0), (box.current.scrollTop = 0));
  }, [plan]);
  const send = async () => {
    if (!plan || !text.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      const [name, said] = await bridge.askSend(row.name, who, to, text);
      setDone({ name, said });
    } catch (e) {
      setError(String(e)); // what was written stays
      // The new session started but the message didn't go: a second try goes to it, not to yet another new one.
      const started = /^Started (.+?), but the message was not sent/.exec(String(e))?.[1];
      if (started && to === null) {
        setPlan((p) => p && ({ ...p, choices: p.choices.map((c) => (c.agent !== who || c.targets.some((x) => x.name === started) ? c : { ...c, targets: [...c.targets, { name: started, status: t.askJustStarted }] })) }));
        setTo(started);
      }
    } finally {
      setBusy(false);
    }
  };
  const chars = [...text].length;
  const back = useBack(open);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        <Dialog.Content className="dialog ask-dialog" aria-describedby={undefined} onCloseAutoFocus={back}>
          <Dialog.Title>{plan ? t.askTitle(who || plan.agent, row.name) : t.askOther}</Dialog.Title>
          {plan === undefined && <p className="text-dim">{t.askLoading}</p>}
          {plan === null && !error && <p className="text-dim">{t.askNobody(row.name)}</p>}
          {done ? (
            <>
              <p role="status">{done.said}</p>
              <div className="flex justify-end gap-2">
                <Dialog.Close asChild><Button>{t.close}</Button></Dialog.Close>
                <Button className="main" autoFocus onClick={() => (onOpen(done.name), onClose())}>{t.openIt(done.name)}</Button>
              </div>
            </>
          ) : plan && (
            <form className="flex min-h-0 flex-col gap-4" onSubmit={(e) => (e.preventDefault(), void send())}>
              {plan.choices.length > 1 && <div role="radiogroup" aria-label={t.askWho} className="either mt-3">
                {plan.choices.map((c) => <Button key={c.agent} role="radio" aria-checked={who === c.agent} disabled={busy} onClick={() => (setWho(c.agent), setTo(first(plan, c.agent)), setError(null))}>{c.agent}</Button>)}
              </div>}
              <fieldset className="mt-3 flex flex-col gap-1">
                <legend className="label">{t.sendTo}</legend>
                {plan.choices.find((c) => c.agent === who)?.targets.map((x) => (
                  <label key={x.name} className="choice"><input type="radio" name="ask-to" className="check" checked={to === x.name} onChange={() => setTo(x.name)} /><span>{x.name}</span><small className="text-dim">{x.status}</small></label>
                ))}
                <label className="choice"><input type="radio" name="ask-to" className="check" checked={to === null} onChange={() => setTo(null)} /><span>{t.askNew(who, plan.new_name)}</span><small className="text-dim cut">{plan.cwd}</small></label>
              </fieldset>
              <textarea
                ref={box}
                className="field ask-text scroller"
                dir="auto"
                aria-label={t.question}
                placeholder={t.questionHint}
                value={text}
                onChange={(e) => (setText(e.target.value), setError(null))}
                onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && (e.preventDefault(), void send())}
              />
              {chars > plan.max_chars && <p className="text-dim">{t.tooLong(chars, plan.max_chars)}</p>}
              {error && <p role="alert" className="text-danger">{error}</p>}
              <div className="flex items-center justify-end gap-2">
                <small className="me-auto text-dim">{t.askHow}</small>
                <Dialog.Close asChild><Button>{t.cancel}</Button></Dialog.Close>
                <Button type="submit" className="main" disabled={busy || !text.trim() || chars > plan.max_chars}>{t.send}</Button>
              </div>
            </form>
          )}
          {!plan && error && <p role="alert" className="text-danger">{error}</p>}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
