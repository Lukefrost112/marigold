import type { Change, Project, Row } from "./types";

/** A part of the sidebar. Waiting on you always comes first, wherever a session belongs otherwise. Beginning and finishing move nothing:
 *  the one that has just finished is the one you want to find where it was. Only those that ended go below. */
export interface Section { key: string; kind: "waiting" | "pinned" | "project" | "rest"; project: string | null; ended: boolean; rows: Row[] }

export function sections(rows: Row[], projects: Project[] = []): Section[] {
  const calm = rows.filter((r) => r.status !== "waiting");
  // Among themselves in the order you gave them; the ones that ended come last.
  const mine = (f: (r: Row) => boolean) => [...calm.filter((r) => f(r) && r.status !== "exited"), ...calm.filter((r) => f(r) && r.status === "exited")];
  const rest = calm.filter((r) => !r.pinned && !r.project);
  const of = (kind: Section["kind"], key: string, rows: Row[], more: Partial<Section> = {}): Section => ({ key, kind, project: null, ended: false, rows, ...more });
  return [
    of("waiting", "waiting", rows.filter((r) => r.status === "waiting")),
    of("pinned", "pinned", mine((r) => !!r.pinned)),
    ...projects.map((p) => of("project", `project ${p.name}`, mine((r) => !r.pinned && r.project === p.name), { project: p.name })),
    of("rest", "rest", rest.filter((r) => r.status !== "exited")),
    of("rest", "exited", rest.filter((r) => r.status === "exited"), { ended: true }),
  ].filter((s) => s.rows.length > 0 || s.kind === "project"); // an empty project is there to be filled
}

/** Every session as the sidebar shows them, top to bottom: Ctrl+1 is the first. */
export const ordered = (rows: Row[], projects?: Project[]): Row[] => sections(rows, projects).flatMap((s) => s.rows);

const place = (name: string, more: Partial<Extract<Change, { do: "place" }>>): Change => ({ do: "place", name, before: null, after: null, pinned: null, project: null, ...more });

/** One place up (-1) or down (1) inside its part; null when it is at the end of it. */
export function step(all: Section[], name: string, by: 1 | -1): Change | null {
  const s = all.find((s) => s.rows.some((r) => r.name === name));
  if (!s) return null;
  const i = s.rows.findIndex((r) => r.name === name);
  const next = s.rows[i + by];
  // The ended ones stay below the others.
  if (!next || (next.status === "exited") !== (s.rows[i]!.status === "exited")) return null;
  return place(name, by < 0 ? { before: next.name } : { after: next.name });
}

/** Let go over a part's title (`over` null), or over the upper or lower half of a session. Null: nothing would change. */
export function drop(all: Section[], name: string, key: string, over: string | null, below: boolean): Change | null {
  const from = all.find((s) => s.rows.some((r) => r.name === name));
  const to = all.find((s) => s.key === key);
  if (!from || !to || over === name) return null;
  const moved = from.kind !== to.kind || from.project !== to.project;
  // Nobody is put among the waiting ones by hand, and a session's state isn't yours to change.
  if (to.kind === "waiting" && moved) return null;
  if (!moved && (over === null || (to.kind === "rest" && from.ended !== to.ended))) return null;
  const where = over === null ? {} : below ? { after: over } : { before: over };
  if (!moved) {
    const at = to.rows.findIndex((r) => r.name === over);
    if (to.rows[at + (below ? 1 : -1)]?.name === name) return null; // it is there already
    return place(name, where);
  }
  if (to.kind === "pinned") return place(name, { ...where, pinned: true });
  return place(name, { ...where, pinned: false, project: to.project ?? "" });
}
