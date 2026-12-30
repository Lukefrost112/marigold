import { DndContext, DragOverlay, PointerSensor, pointerWithin, useDraggable, useDroppable, useSensor, useSensors, type DragMoveEvent } from "@dnd-kit/core";
import { Add01Icon, FolderAddIcon, Search01Icon, SidebarLeftIcon } from "@hugeicons/core-free-icons";
import { Foot } from "./foot";
import { RowMenu } from "./actions";
import { useRef, useState, type ComponentProps, type ReactNode } from "react";
import { drop, type Section } from "./arrange";
import { Face, ProjectHead, useArrange } from "./projects";
import { AgainCard } from "./first";
import { t } from "./words";
import { seen, since, statusLine, quiet, waitsFor } from "./logic";
import type { Change, Project, Row, Sessions, Which } from "./types";
import { count, ICON, running, said, size } from "./work";
import { Glide, useFinished, useUnseen, zoom } from "./motion";
import { Icon, IconButton, State, Tip } from "./ui";

interface Props {
  /** Linux doesn't answer: the list is the last one known. */
  lost?: boolean; /** The row above the sessions: what they say to each other. */ talks?: ReactNode; data: Sessions | null; selected: string | null; folded: boolean; now: number; onSelect: (name: string) => void; onFold: () => void; onSearch: () => void; onNew: () => void; onSettings: (page?: "remote") => void; onAct: ComponentProps<typeof RowMenu>["run"]; onAgent: (session: Row, which: Which) => void; onNewIn: (p: Project) => void; onProject: (p: Project | "new") => void; /** The key to this one, for a moment. */ hint: { name: string; key: string } | null }

/** Which projects are folded: this window's own business, so kept here. */
function useFolded(): [Set<string>, (name: string) => void] {
  const [all, set] = useState(() => new Set<string>(JSON.parse(localStorage.getItem("folded-projects") ?? "[]") as string[]));
  const flip = (name: string) => {
    const next = new Set(all);
    if (!next.delete(name)) next.add(name);
    localStorage.setItem("folded-projects", JSON.stringify([...next]));
    set(next);
  };
  return [all, flip];
}

/** What a session is held over: a part's title (`over` null), or the upper or lower half of another session. */
interface Target { key: string; over: string | null; below: boolean; change: Change }

export function Sidebar({ data, selected, folded, lost, now, onSelect, onFold, onSearch, onNew, onSettings, onAct, onAgent, onNewIn, onProject, hint, talks }: Props) {
  const { sections, projects, arrange } = useArrange();
  const [closed, flip] = useFolded();
  const [held, setHeld] = useState<Row | null>(null);
  const [target, setTarget] = useState<Target | null>(null);
  // A click that trembles is still a click.
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));
  // A move comes with what was under the pointer before it; that it is over something else now comes by itself (onDragOver).
  const over = (e: DragMoveEvent) => {
    const at = e.over?.data.current as { key: string; name: string | null } | undefined;
    const me = e.active.rect.current.translated;
    if (!at || !me) return setTarget(null);
    const below = me.top + me.height / 2 > e.over!.rect.top + e.over!.rect.height / 2;
    const change = drop(sections, String(e.active.id), at.key, at.name, below);
    setTarget((old) => (!change ? null : old?.key === at.key && old.over === at.name && old.below === below ? old : { key: at.key, over: at.name, below, change }));
  };
  const end = () => (setHeld(null), setTarget(null));
  const finished = useFinished(data);
  const unseen = useUnseen(data, selected);
  // Let go of here: when the list says so too, it is there, and only the others move.
  const put = useRef<{ name: string; at: number } | null>(null);
  const dropped = () => {
    if (target && held) (put.current = { name: held.name, at: performance.now() }), arrange(target.change);
    end();
  };
  // What the rows below have to make room for, or move up to.
  const order = sections.map((s) => [s.key, ...(!folded && s.project !== null && closed.has(s.project) ? [] : s.rows.map((r) => `${r.name} ${folded ? 0 : under(r).length}`))].join()).join("|");
  const grouped = sections.some((s) => s.kind === "pinned" || s.kind === "project");
  const firstRest = sections.find((s) => s.kind === "rest")?.key;
  const row = (r: Row, s: Section) => <Session key={r.name} row={r} part={s.key} mark={target?.over === r.name ? (target.below ? "after" : "before") : undefined} finished={finished(r)} fresh={unseen(r)} hint={hint?.name === r.name ? hint.key : undefined} folded={folded} on={r.name === selected} now={now} onSelect={onSelect} onAct={onAct} onAgent={onAgent} />;
  return (
    <nav aria-label={t.sessions} className="pane" data-folded={folded || undefined}>
      <header>
        {!folded && <h2>{t.sessions}</h2>}
        <IconButton label={t.keyed(t.newSession, "Ctrl+Shift+N")} i={Add01Icon} onClick={onNew} />
        <IconButton label={t.keyed(t.search, "Ctrl+K")} i={Search01Icon} onClick={onSearch} />
        <IconButton label={t.keyed(folded ? t.showSidebar : t.foldSidebar, "Ctrl+B")} i={SidebarLeftIcon} onClick={onFold} />
      </header>
      {!folded && data && data.rows.length > 0 && data.left && data.left.length > 0 && <AgainCard left={data.left} />}
      {talks}
      <DndContext sensors={sensors} collisionDetection={pointerWithin} onDragStart={(e) => setHeld(data?.rows.find((r) => r.name === e.active.id) ?? null)} onDragMove={over} onDragOver={over} onDragCancel={end} onDragEnd={dropped}>
        <div className="rows scroller" data-holding={held ? "" : undefined} data-lost={lost || undefined}>
        <Glide order={order} view={folded} put={put.current && performance.now() - put.current.at < 1500 ? `row ${put.current.name}` : null}>
          {sections.map((s) => {
            const title = s.kind === "pinned" ? t.pinnedPart : s.project ?? (s.kind === "rest" && s.key === firstRest && grouped ? t.otherSessions : null);
            const shut = !folded && s.project !== null && closed.has(s.project);
            return (
              <section key={s.key} aria-label={title ?? t.groups[s.kind === "waiting" ? "waiting" : s.ended ? "exited" : "rest"]} data-part={title ? "" : undefined} data-onto={(target?.key === s.key && target.over === null) || undefined}>
                {title && !folded && (
                  <Onto part={s.key} glide={`part ${s.key}`}>
                    {s.kind === "project" ? <ProjectHead section={s} folded={shut} onFold={() => flip(s.project!)} onNew={onNewIn} onEdit={onProject} /> : <h3 className="part-head">{title}</h3>}
                  </Onto>
                )}
                {!shut && s.rows.map((r) => row(r, s))}
                {!folded && !shut && s.kind === "project" && s.rows.length === 0 && <Onto part={s.key} glide={`empty ${s.key}`}><small className="part-empty">{t.dropInProject}</small></Onto>}
              </section>
            );
          })}
          {!folded && data && !data.error && data.rows.length > 0 && <button type="button" className="part-new" data-glide="new" onClick={() => onProject("new")}><Icon i={FolderAddIcon} size={18} />{projects.length ? t.newProjectMore : t.newProject}</button>}
        </Glide>
        </div>
        {/* It is placed in the pixels of the pointer, so the text size of the settings stays out of it, and is only in what it shows. */}
        <DragOverlay dropAnimation={null} style={{ zoom: 1 / zoom() }}>{held && <div className="row held" style={{ zoom: zoom() }}><Face row={held} />{!folded && <span className="name cut" dir="auto">{held.name}</span>}</div>}</DragOverlay>
      </DndContext>
      {!folded && <Foot heavy={data?.heavy} now={now} onSession={onSelect} onSettings={onSettings} />}
    </nav>
  );
}

/** What runs under a session, a line each; more than one command is one line. `id` null: it can't be opened yet; "": it opens the session. */
function under(r: Row): { key: string; what: Which["what"]; id: string | null; text: string; more?: string; tip?: string }[] {
  const w = running(r.work);
  return [
    ...w.flows.map((f) => ({ key: f.id, what: "flow" as const, id: f.id, text: f.name, more: t.ofAll(size(f).done, size(f).all), tip: t.flowAt(size(f), "") })),
    ...w.helpers.map((h, i) => ({ key: h.id ?? `h${i}`, what: "helper" as const, id: h.id, text: h.desc, tip: h.activity })),
    ...(w.jobs.length === 1 ? w.jobs.map((j) => ({ key: j.id, what: "job" as const, id: j.id, text: j.what || j.command, tip: j.command })) : w.jobs.length ? [{ key: "jobs", what: "job" as const, id: "", text: t.background(w.jobs.length), tip: w.jobs.map((j) => j.what || j.command).join("\n") }] : []),
  ];
}

/** A place in the sidebar that isn't a session, to drop one on. */
let onto = 0;
function Onto({ part, glide, children }: { part: string; glide: string; children: ReactNode }) {
  const [id] = useState(() => `onto ${++onto}`);
  const { setNodeRef } = useDroppable({ id, data: { key: part, name: null } });
  return <div ref={setNodeRef} data-glide={glide}>{children}</div>;
}

function Session({ row, part, mark, finished, fresh, hint, folded, on, now, onSelect, onAct, onAgent }: { row: Row; part: string; mark?: "before" | "after"; finished: boolean; fresh: boolean; hint?: string; folded: boolean; on: boolean; now: number; onSelect: (n: string) => void; onAct: Props["onAct"]; onAgent: Props["onAgent"] }) {
  const line = statusLine(row);
  const live = running(row.work), runs = count(live);
  const drag = useDraggable({ id: row.name });
  const place = useDroppable({ id: `row ${row.name}`, data: { key: part, name: row.name } });
  const b = (
    <button
      ref={(el) => (drag.setNodeRef(el), place.setNodeRef(el))}
      {...drag.listeners}
      type="button" className="row" data-glide={`row ${row.name}`} data-s={seen(row)} data-new={fresh || undefined} data-mark={mark} data-held={drag.isDragging || undefined} aria-current={on || undefined} aria-label={[t.session(row.name, t.agents[row.agent], line), ...(fresh ? [t.isNew] : []), ...(folded ? said(live).map((p) => p.text) : [])].join(", ")} onClick={() => onSelect(row.name)}
    >
      <Face row={row} />
      {folded && runs > 0 && <b className="badge" aria-hidden>{runs}</b>}
      {folded ? <State status={seen(row)} others={!!waitsFor(row)} failed={row.failed} still={!!quiet(row, now)} finished={finished} /> : (
        <span className="words">
          <span className="name cut" dir="auto">{row.name}</span>
          <small><State status={seen(row)} others={!!waitsFor(row)} failed={row.failed} still={!!quiet(row, now)} finished={finished} /><span className="line" dir="auto" title={line}>{(row.status === "waiting" && /^Run (.+)\?$/s.exec(line)?.[1]) || line || t.ready}</span>{hint ? <kbd dir="ltr">{hint}</kbd> : <time>{since(row.since_ms, now)}</time>}</small>
        </span>
      )}
    </button>
  );
  const menu = <RowMenu row={row} run={onAct} wrap={folded ? (x) => <Tip side="end" text={<>{row.name}{line && <><br />{line}</>}{runs > 0 && <><br />{said(live).map((p) => p.text).join(", ")}</>}</>}>{x}</Tip> : undefined}>{b}</RowMenu>;
  const all = under(row);
  if (folded || all.length === 0) return menu;
  // What runs under it: up to three lines, else two and what else there is.
  const shown = all.length > 3 ? all.slice(0, 2) : all;
  const has = (id: string | null) => shown.some((s) => s.id === id);
  const rest = { flows: live.flows.filter((f) => !has(f.id)), helpers: live.helpers.filter((h) => !has(h.id)), jobs: live.jobs };
  return (
    <>
      {menu}
      <ul className="subs" data-glide={`subs ${row.name}`} aria-label={t.runningUnder(row.name)}>
        {shown.map((s, i) => {
          const words = <><Icon i={ICON[s.what]} size={14} /><small className="cut flex-1" dir="auto">{s.text}</small>{s.more && <small className="flex-none tabular-nums">{s.more}</small>}</>;
          return (
            <li key={s.key} title={s.tip || undefined} data-n={i}>
              {s.id !== null ? <button type="button" className="sub" aria-label={t.openAgent([s.text, s.more].filter(Boolean).join(", "))} onClick={() => (s.id === "" ? onSelect(row.name) : onAgent(row, { what: s.what, id: s.id! }))}>{words}</button> : <span className="sub">{words}</span>}
            </li>
          );
        })}
        {shown.length < all.length && <li><button type="button" className="sub" onClick={() => onSelect(row.name)}><small className="cut text-dim" title={t.runs(rest)}>{t.andMore(t.runs(rest))}</small></button></li>}
      </ul>
    </>
  );
}
