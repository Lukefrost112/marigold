import { Alert02Icon, HelpCircleIcon, Tick02Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon, type IconSvgElement } from "@hugeicons/react";
import { clsx } from "clsx";
import { Tooltip } from "radix-ui";
import { Component, type ComponentPropsWithRef, type ReactNode } from "react";
import type { Status } from "./types";

export const cn = clsx;

/** For a dialog's onEscapeKeyDown: Esc empties a search box first, and closes the dialog only after that. */
export function searchFirst(e: KeyboardEvent) {
  const box = document.activeElement;
  if (box instanceof HTMLInputElement && box.dataset.search !== undefined && box.value) {
    e.preventDefault();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(box, "");
    box.dispatchEvent(new Event("input", { bubbles: true }));
  }
}

/** One icon set, one line weight. */
export const Icon = ({ i, size = 20 }: { i: IconSvgElement; size?: number }) => <HugeiconsIcon icon={i} size={size} strokeWidth={1.8} aria-hidden />;

export function Button({ className, ...p }: ComponentPropsWithRef<"button">) {
  return <button type="button" className={cn("btn", className)} {...p} />;
}

/** An icon alone always has a name, shown on hover. */
export function IconButton({ label, i, size, className, ...p }: { label: string; i: IconSvgElement; size?: number } & ComponentPropsWithRef<"button">) {
  return <Tip text={label}><Button className={cn("round", className)} aria-label={label} {...p}><Icon i={i} size={size} /></Button></Tip>;
}

export function Tip({ text, side = "bottom", children }: { text: ReactNode; side?: "bottom" | "end"; children: ReactNode }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>{children}</Tooltip.Trigger>
      <Tooltip.Portal><Tooltip.Content side={side === "bottom" ? side : "right"} sideOffset={6} collisionPadding={8} className="tip">{text}</Tooltip.Content></Tooltip.Portal>
    </Tooltip.Root>
  );
}

/** They all run after the page's own clock, so ones that are drawn anew go on where the others were. */
const inStep = (e: HTMLElement | null) => e?.getAnimations?.({ subtree: true }).forEach((a) => (a.startTime = 0));
/** Something is going on: three bodies that circle each other (orbit.svg). */
/** `still`: nothing has come from it for a while. */
/** `others`: it waits, and what it has sent out works: three lights that take turns, and nothing travels. `shape`: a bigger one, in space (scripts/shapes.mjs). */
export function Dots({ label, still, others, shape }: { label?: string; still?: boolean; others?: boolean; shape?: string }) {
  if (others) return <span ref={inStep} className="dots" data-others role={label ? "img" : undefined} aria-label={label} aria-hidden={!label}><b /><b /><b /></span>;
  return <span ref={inStep} className="dots" data-shape={shape} data-still={still || undefined} role={label ? "img" : undefined} aria-label={label} aria-hidden={!label}><i /></span>;
}

/** A session's state as a shape, not only a colour. One that has ended has none. `finished`: a moment ago, so the tick draws itself. */
export const State = ({ status, finished, failed, still, others }: { status: Status; others?: boolean; finished?: boolean; /** At its prompt because of an error. */ failed?: boolean; still?: boolean }) => (
  <span className="state" data-failed={(status === "idle" && failed) || undefined} data-finished={(status === "idle" && finished && !failed) || undefined}>{status === "waiting" ? <Icon i={HelpCircleIcon} /> : status === "working" ? <Dots still={still} others={others} /> : status === "idle" && <Icon i={failed ? Alert02Icon : Tick02Icon} />}</span>
);

/** What breaks in here takes only this down, not the window. `of`: what is drawn; another one gets a new try. */
export class Boundary extends Component<{ of: unknown; fallback: ReactNode; children: ReactNode }, { of: unknown; broken: boolean }> {
  state = { of: this.props.of, broken: false };
  static getDerivedStateFromProps(p: { of: unknown }, s: { of: unknown }) {
    return p.of === s.of ? null : { of: p.of, broken: false };
  }
  static getDerivedStateFromError() {
    return { broken: true };
  }
  render() {
    return this.state.broken ? this.props.fallback : this.props.children;
  }
}
