import { Dialog } from "radix-ui";
import { useState } from "react";
import { bridge } from "./bridge";
import { aisHere } from "./first";
import { t } from "./words";
import type { Row } from "./types";
import { useBack } from "./motion";
import { Button } from "./ui";

/** Hand a session's work over to another agent: a new session that is told what was asked, done and said. The old one stays. */
export function HandDialog({ open, row, onOpen, onClose }: { open: boolean; row: Row; onOpen: (name: string) => void; onClose: () => void }) {
  const all = aisHere().filter((a) => a !== row.agent).map((a) => t.agents[a]);
  const [who, setWho] = useState(all[0] ?? "");
  const [next, setNext] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<{ name: string; said: string } | null>(null);
  const go = async () => {
    if (busy || !who) return;
    setBusy(true);
    setError(null);
    try {
      const [name, said] = await bridge.handOver(row.name, who, next);
      setDone({ name, said });
    } catch (e) {
      setError(String(e)); // what was written stays
    } finally {
      setBusy(false);
    }
  };
  const back = useBack(open);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        <Dialog.Content className="dialog ask-dialog" aria-describedby={undefined} onCloseAutoFocus={back}>
          <Dialog.Title>{t.handTitle(row.name, who)}</Dialog.Title>
          {done ? (
            <>
              <p role="status">{done.said}</p>
              <div className="flex justify-end gap-2">
                <Dialog.Close asChild><Button>{t.close}</Button></Dialog.Close>
                <Button className="main" autoFocus onClick={() => (onOpen(done.name), onClose())}>{t.openIt(done.name)}</Button>
              </div>
            </>
          ) : (
            <form className="flex min-h-0 flex-col gap-4" onSubmit={(e) => (e.preventDefault(), void go())}>
              {all.length > 1 && <div role="radiogroup" aria-label={t.handWho} className="either mt-3">
                {all.map((a) => <Button key={a} role="radio" aria-checked={who === a} disabled={busy} onClick={() => (setWho(a), setError(null))}>{a}</Button>)}
              </div>}
              <p className="text-dim">{t.handHow(row.name, who)}</p>
              <label className="flex flex-col gap-1">
                <span className="label">{t.handNext}</span>
                <textarea className="field hand-text scroller" dir="auto" autoFocus placeholder={t.handNextHint} value={next} onChange={(e) => (setNext(e.target.value), setError(null))} onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && (e.preventDefault(), void go())} />
              </label>
              {error && <p role="alert" className="text-danger">{error}</p>}
              <div className="flex items-center justify-end gap-2">
                <Dialog.Close asChild><Button>{t.cancel}</Button></Dialog.Close>
                <Button type="submit" className="main" disabled={busy || !who}>{busy ? t.handBusy : t.handGo}</Button>
              </div>
            </form>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
