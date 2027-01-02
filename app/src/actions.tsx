import { ArrowDown01Icon, ArrowMoveUpRightIcon, ArrowRight01Icon, ArrowUp01Icon, BubbleChatQuestionIcon, LinkSquare02Icon, Delete02Icon, Folder01Icon, FolderAddIcon, MoreHorizontalIcon, PaintBoardIcon, PencilEdit02Icon, PinIcon, PinOffIcon, RotateClockwiseIcon, SmileIcon, StopCircleIcon, Tick02Icon } from "@hugeicons/core-free-icons";
import { ContextMenu, Dialog, DropdownMenu } from "radix-ui";
import { useState, type ReactNode } from "react";
import { bridge } from "./bridge";
import { aisHere } from "./first";
import { t } from "./words";
import type { Row } from "./types";
import { Button, Icon } from "./ui";
import { AskDialog } from "./ask";
import { HandDialog } from "./hand";
import { Leaving, useBack } from "./motion";
import { step } from "./arrange";
import { Dot, IconDialog, ProjectDialog, TAGS, useArrange } from "./projects";

/** What you can do to a session, from its row (right click, or the Menu key) and from the chat's header (More). */
export type Act = "rename" | "ask" | "hand" | "restart" | "stop" | "remove" | "icon" | "newproject" | "plan" | "cli";

export function acts(row: Row): { act: Act; name: string; i: typeof PencilEdit02Icon; danger?: boolean; keys?: string }[] {
  const ended = row.status === "exited";
  // A second opinion, for a running agent: from the only other one here, or from one that you choose there.
  const all = row.agent === "other" ? [] : aisHere().filter((a) => a !== row.agent);
  const others = ended ? [] : all;
  return [
    { act: "rename", name: t.rename, i: PencilEdit02Icon, keys: "F2" },
    ...(others.length ? [{ act: "ask" as const, name: t.askThis(others.length === 1 ? t.agents[others[0]!] : null), i: BubbleChatQuestionIcon }] : []),
    // Also when it has ended: then its work may be what is left to do.
    ...(all.length ? [{ act: "hand" as const, name: t.handThis(all.length === 1 ? t.agents[all[0]!] : null), i: ArrowMoveUpRightIcon }] : []),
    ...(ended ? [] : [{ act: "cli" as const, name: t.openCli, i: LinkSquare02Icon }]),
    { act: "restart", name: ended ? t.restart : t.restartRunning, i: RotateClockwiseIcon },
    ended ? { act: "remove", name: t.removeFromList, i: Delete02Icon, danger: true } : { act: "stop", name: t.stopRunning, i: StopCircleIcon, danger: true },
  ];
}

/** The menus open a dialog (rename, or the question before stopping a running program); this keeps which. */
export function useSessionActions(onRenamed: (from: string, to: string) => void, onError: (e: string) => void, onOpen: (name: string) => void) {
  const [asking, setAsking] = useState<{ act: Act; row: Row } | null>(null);
  const run = (act: Act, row: Row) => {
    // Restarting a running session ends what it is doing, so it asks first, as stopping does.
    if (act === "cli") return void bridge.openTerminal(row.name).catch((e) => onError(String(e)));
    if (act === "rename" || act === "ask" || act === "hand" || act === "icon" || act === "newproject" || act === "stop" || act === "plan" || (act === "restart" && row.status !== "exited")) return setAsking({ act, row });
    void (act === "restart" ? bridge.restartSession(row.name) : bridge.removeSession(row.name)).catch((e) => onError(String(e)));
  };
  const close = () => setAsking(null);
  const dialog = (
    <Leaving of={asking}>{({ act, row }, open) => (
      act === "ask" ? <AskDialog open={open} row={row} onOpen={onOpen} onClose={close} />
      : act === "hand" ? <HandDialog open={open} row={row} onOpen={onOpen} onClose={close} />
      : act === "icon" ? <IconDialog open={open} row={row} onClose={close} onError={onError} />
      : act === "newproject" ? <ProjectDialog open={open} session={row} onClose={close} />
      : <Asked open={open} onClose={close}>
          {act === "rename"
            ? <Rename row={row} onDone={(to) => (close(), to !== row.name && onRenamed(row.name, to))} />
            : <Confirm row={row} act={act} onDone={close} onError={onError} />}
        </Asked>
    )}</Leaving>
  );
  return { run, dialog };
}

function Asked({ open, onClose, children }: { open: boolean; onClose: () => void; children: ReactNode }) {
  const back = useBack(open);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        <Dialog.Content className="dialog small" aria-describedby={undefined} onCloseAutoFocus={back}>{children}</Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function Rename({ row, onDone }: { row: Row; onDone: (to: string) => void }) {
  const [to, setTo] = useState(row.name);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    setBusy(true);
    try {
      onDone(await bridge.renameSession(row.name, to.trim()));
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };
  return (
    <form className="flex flex-col gap-4" onSubmit={(e) => (e.preventDefault(), void save())}>
      <Dialog.Title>{t.renameTitle(row.name)}</Dialog.Title>
      <input className="field" autoFocus dir="auto" spellCheck={false} aria-label={t.name} value={to} onFocus={(e) => e.currentTarget.select()} onChange={(e) => (setTo(e.target.value), setError(null))} />
      {error && <p role="alert" className="text-danger">{error}</p>}
      <div className="flex justify-end gap-2">
        <Dialog.Close asChild><Button>{t.cancel}</Button></Dialog.Close>
        <Button type="submit" className="main" disabled={busy || !to.trim()}>{t.rename}</Button>
      </div>
    </form>
  );
}

function Confirm({ row, act, onDone, onError }: { row: Row; act: Act; onDone: () => void; onError: (e: string) => void }) {
  const stop = act === "stop", plan = act === "plan";
  const go = () => {
    onDone();
    void (stop ? bridge.stopSession(row.name) : bridge.restartSession(row.name, plan)).catch((e) => onError(String(e)));
  };
  return (
    <div className="flex flex-col gap-4">
      <Dialog.Title>{stop ? t.stopTitle(row.name) : (plan ? t.planTitle : t.restartTitle)(row.name)}</Dialog.Title>
      <p className="text-dim">{stop ? t.stopText : plan ? t.planText : t.restartText}</p>
      <div className="flex justify-end gap-2">
        <Dialog.Close asChild><Button className="soft">{t.cancel}</Button></Dialog.Close>
        <Button className="danger" onClick={go}>{stop ? t.stop : plan ? t.planGo : t.restart}</Button>
      </div>
    </div>
  );
}

/** The session's menu, the same behind a right click and behind More. */
function Items({ M, row, run }: { M: typeof ContextMenu; row: Row; run: (a: Act, r: Row) => void }) {
  const { sections, projects, arrange } = useArrange();
  const all = acts(row);
  const act = (a: (typeof all)[number]) => (
    <M.Item key={a.act} className="menu-item" data-danger={a.danger || undefined} onSelect={() => run(a.act, row)}><Icon i={a.i} /><span className="flex-1">{a.name}</span>{a.keys && <small><kbd>{a.keys}</kbd></small>}</M.Item>
  );
  const move = (by: 1 | -1) => {
    const change = step(sections, row.name, by);
    return <M.Item className="menu-item" disabled={!change} onSelect={() => arrange(change)}><Icon i={by < 0 ? ArrowUp01Icon : ArrowDown01Icon} /><span className="flex-1">{by < 0 ? t.moveUp : t.moveDown}</span><small><kbd>{by < 0 ? "Alt+↑" : "Alt+↓"}</kbd></small></M.Item>;
  };
  const sub = (name: string, icon: typeof PinIcon, children: ReactNode) => (
    <M.Sub>
      <M.SubTrigger className="menu-item"><Icon i={icon} /><span className="flex-1">{name}</span><Icon i={ArrowRight01Icon} size={16} /></M.SubTrigger>
      <M.Portal><M.SubContent className="menu scroller z-50 max-h-[80vh] w-52 overflow-y-auto" sideOffset={4} collisionPadding={8}>{children}</M.SubContent></M.Portal>
    </M.Sub>
  );
  const choice = (value: string, name: string, mark?: ReactNode) => <M.RadioItem key={value} value={value} className="menu-item">{mark}<span className="cut flex-1" dir="auto">{name}</span><M.ItemIndicator><Icon i={Tick02Icon} size={18} /></M.ItemIndicator></M.RadioItem>;
  return (
    <>
      {all.slice(0, -2).map(act)}
      <M.Separator className="menu-line" />
      <M.Item className="menu-item" onSelect={() => arrange({ do: "pin", name: row.name, on: !row.pinned })}><Icon i={row.pinned ? PinOffIcon : PinIcon} /><span className="flex-1">{row.pinned ? t.unpin : t.pin}</span></M.Item>
      {move(-1)}
      {move(1)}
      {sub(t.project, Folder01Icon, <>
        <M.RadioGroup value={row.project ?? ""} onValueChange={(project) => arrange({ do: "project", name: row.name, project })}>
          {choice("", t.noProject)}
          {projects.map((p) => choice(p.name, p.name))}
        </M.RadioGroup>
        <M.Separator className="menu-line" />
        <M.Item className="menu-item" onSelect={() => run("newproject", row)}><Icon i={FolderAddIcon} /><span className="flex-1">{t.newProjectMore}</span></M.Item>
      </>)}
      {sub(t.color, PaintBoardIcon, (
        <M.RadioGroup value={row.color ?? ""} onValueChange={(c) => arrange({ do: "color", name: row.name, color: TAGS.find((x) => x === c) ?? null })}>
          {choice("", t.noColor)}
          {TAGS.map((c) => choice(c, t.colors[c], <Dot tag={c} />))}
        </M.RadioGroup>
      ))}
      <M.Item className="menu-item" onSelect={() => run("icon", row)}><Icon i={SmileIcon} /><span className="flex-1">{t.iconMore}</span></M.Item>
      <M.Separator className="menu-line" />
      {all.slice(-2).map(act)}
    </>
  );
}

/** Right click (or the Menu key) on a session row. `wrap` puts a tooltip round the trigger itself, so both reach the button. */
export function RowMenu({ row, run, wrap = (x) => x, children }: { row: Row; run: (a: Act, r: Row) => void; wrap?: (trigger: ReactNode) => ReactNode; children: ReactNode }) {
  return (
    <ContextMenu.Root>
      {wrap(<ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>)}
      <ContextMenu.Portal>
        <ContextMenu.Content className="menu z-50 w-60" aria-label={t.sessionMenu(row.name)} collisionPadding={8}><Items M={ContextMenu} row={row} run={run} /></ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}

/** The same menu behind the header's More button. */
export function MoreMenu({ row, run }: { row: Row; run: (a: Act, r: Row) => void }) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger className="btn round" aria-label={t.more(row.name)}><Icon i={MoreHorizontalIcon} /></DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        {/* Radix's two menus have the same parts. */}
        <DropdownMenu.Content align="end" sideOffset={4} className="menu grows z-50 w-60" collisionPadding={8}><Items M={DropdownMenu as unknown as typeof ContextMenu} row={row} run={run} /></DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
