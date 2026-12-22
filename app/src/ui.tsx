import { HelpCircleIcon, Tick02Icon } from "@hugeicons/core-free-icons";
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
export function Dots({ label }: { label?: string }) {
  return <span ref={inStep} className="dots" role={label ? "img" : undefined} aria-label={label} aria-hidden={!label}><i /></span>;
}

/** A session's state as a shape, not only a colour. One that has ended has none. `finished`: a moment ago, so the tick draws itself. */
export const State = ({ status, finished }: { status: Status; finished?: boolean }) => (
  <span className="state" data-finished={(status === "idle" && finished) || undefined}>{status === "waiting" ? <Icon i={HelpCircleIcon} /> : status === "working" ? <Dots /> : status === "idle" && <Icon i={Tick02Icon} />}</span>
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
