import { ArrowDown01Icon, ArrowRight01Icon, ArrowUp01Icon, Add01Icon, Delete02Icon, Folder01Icon, PencilEdit02Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { ContextMenu, Dialog } from "radix-ui";
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { bridge } from "./bridge";
import { ICONS } from "./icons";
import { initials, shortPath } from "./logic";
import type { Section } from "./arrange";
import { TAGS, type Agent, type Change, type Project, type Row, type Tag } from "./types";
import { FolderBrowser, FolderField } from "./folders";
import { useBack } from "./motion";
import { Button, Icon, cn } from "./ui";
import { t } from "./words";

/** How the sessions are arranged, for the sidebar and both session menus. */
export interface Arranging { sections: Section[]; projects: Project[]; arrange: (c: Change | null) => void }
export const Arrange = createContext<Arranging>({ sections: [], projects: [], arrange: () => {} });
export const useArrange = () => useContext(Arrange);

// As large as the tile itself, with the drawing in its middle: a small one apart from it is rounded to other pixels at 90% or
// 125%, and sits a little off. The middle of the flower is its ring, half a step under the middle of its outline.
const SIDE = (24 * 32) / 18, EDGE = (24 - SIDE) / 2, LOWER: Record<string, number> = { flower: 0.5 };
const Centred = ({ name }: { name: string }) => <HugeiconsIcon icon={ICONS[name]!} size="100%" strokeWidth={1.8} viewBox={`${EDGE} ${EDGE + (LOWER[name] ?? 0)} ${SIDE} ${SIDE}`} aria-hidden />;

/** More than one kind of agent is in the list: then a session that isn't Claude's has a mark in the corner of its tile. */
export const Mixed = createContext(false);
export const mixed = (rows: readonly { agent: Agent }[]) => new Set(rows.map((r) => r.agent)).size > 1;
// Drawn for 14 px, lines as heavy as the icons'. Gemini: the twins (♊). ChatGPT: Codex, a bound book. Not their makers' logos.
const MARKS: Partial<Record<Agent, ReactNode>> = {
  gemini: <path d="M4.2 4.3c1.9.7 3.7.7 5.6 0M4.2 9.7c1.9-.7 3.7-.7 5.6 0M5.7 4.75v4.5M8.3 4.75v4.5" />,
  chatgpt: <path d="M7 5.1c-.9-.7-2-.9-3-.8v5.1c1 0 2.1.2 3 .9.9-.7 2-.9 3-.9V4.3c-1-.1-2.1.1-3 .8zm0 0v5.2" />,
};

/** What a session goes by: its icon, or its initials until it has one, in its colour. */
export const Face = ({ row }: { row: Row }) => {
  const mark = useContext(Mixed) ? MARKS[row.agent] : undefined;
  return (
    <span className="face" data-tag={row.color ?? undefined} aria-hidden>
      {row.icon && ICONS[row.icon] ? <Centred name={row.icon} /> : initials(row.name)}
      {mark && <svg className="agent-mark" data-agent={row.agent} viewBox="0 0 14 14"><title>{t.agents[row.agent]}</title>{mark}</svg>}
    </span>
  );
};

export const Dot = ({ tag }: { tag: Tag }) => <span className="tag-dot" data-tag={tag} aria-hidden />;
export { TAGS };

function Small({ open, title, onClose, children }: { open: boolean; title: string; onClose: () => void; children: ReactNode }) {
  const back = useBack(open);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="shade" />
        <Dialog.Content className="dialog small" aria-describedby={undefined} onCloseAutoFocus={back}><Dialog.Title>{title}</Dialog.Title>{children}</Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** A picture by hand; most sessions pick their own (`marigold hook` asks them). */
export function IconDialog({ open, row, onClose, onError }: { open: boolean; row: Row; onClose: () => void; onError: (e: string) => void }) {
  const pick = (icon: string | null) => (onClose(), void bridge.arrange({ do: "icon", name: row.name, icon }).catch((e) => onError(String(e))));
  return (
    <Small open={open} title={t.iconTitle(row.name)} onClose={onClose}>
      <div className="icon-grid" role="group" aria-label={t.icon} data-tag={row.color ?? undefined}>
        {Object.entries(ICONS).map(([n, i]) => <button key={n} type="button" aria-label={n} title={n} aria-pressed={row.icon === n} onClick={() => pick(n)}><Icon i={i} /></button>)}
      </div>
      <div className="mt-4 flex justify-end gap-2">
        {row.icon && <Button onClick={() => pick(null)}>{t.noIcon}</Button>}
        <Dialog.Close asChild><Button className="soft">{t.cancel}</Button></Dialog.Close>
      </div>
    </Small>
  );
}

/** A new project (with `session` in it when it came from a session's menu), or an existing one. */
export function ProjectDialog({ open, project, session, onClose }: { open: boolean; project?: Project; session?: Row; onClose: () => void }) {
  const [name, setName] = useState(project?.name ?? "");
  const [folder, setFolder] = useState(shortPath(project?.folder ?? ""));
  const [browsing, setBrowsing] = useState(false);
  const [folders, setFolders] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!project) void bridge.folders().then((f) => setFolders([...new Set([...(session ? [session.cwd] : []), ...f.recent])].slice(0, 6)));
  }, [project, session]);
  const save = async () => {
    try {
      const at = folder.trim() ? await bridge.expandFolder(folder.trim()) : null;
      await bridge.arrange(project ? { do: "edit_project", project: project.name, to: name.trim(), folder: at } : { do: "new_project", project: name.trim(), folder: at, name: session?.name ?? null });
      onClose();
    } catch (e) {
      setError(String(e));
    }
  };
  const back = () => (setBrowsing(false), setTimeout(() => document.querySelector<HTMLElement>("[data-folder]")?.focus()));
  // A project's folder names it, as when you pick one of the chips.
  const pick = (f: string) => (setFolder(shortPath(f)), setName((n) => n || f.split("/").pop()!), setError(null), back());
  if (browsing) return <Small open={open} title={t.chooseFolder} onClose={onClose}><FolderBrowser at={folder} onPick={pick} onBack={back} /></Small>;
  return (
    <Small open={open} title={project ? t.editProjectTitle(project.name) : t.newProject} onClose={onClose}>
      <form className="mt-4 flex flex-col gap-4" onSubmit={(e) => (e.preventDefault(), void save())}>
        <label className="flex flex-col gap-2">
          <span className="label">{t.name}</span>
          <input className="field" autoFocus dir="auto" spellCheck={false} maxLength={40} value={name} onChange={(e) => (setName(e.target.value), setError(null))} />
        </label>
        <div className="flex flex-col gap-2">
          <FolderField label={t.projectFolder} value={folder} describedBy="project-folder" onChange={(f) => (setFolder(f), setError(null))} onBrowse={() => setBrowsing(true)} />
          <small id="project-folder">{t.projectFolderHow}</small>
        </div>
        {folders.length > 0 && (
          <div className="flex flex-wrap gap-1" role="group" aria-label={t.folders}>
            {folders.map((f) => (
              <button key={f} type="button" className={cn("chip", folder === shortPath(f) && "on")} title={f} aria-pressed={folder === shortPath(f)}
                onClick={() => (setFolder(shortPath(f)), setName((n) => n || f.replace(/\/+$/, "").split("/").pop()!))}><Icon i={Folder01Icon} size={16} /><span className="cut" dir="ltr">{shortPath(f)}</span></button>
            ))}
          </div>
        )}
        {error && <p role="alert" className="text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <Dialog.Close asChild><Button>{t.cancel}</Button></Dialog.Close>
          <Button type="submit" className="main" disabled={!name.trim()}>{project ? t.save : t.create}</Button>
        </div>
      </form>
    </Small>
  );
}

/** A project's title: a click folds it; its own menu has the rest. */
export function ProjectHead({ section, folded, onFold, onNew, onEdit }: { section: Section; folded: boolean; onFold: () => void; onNew: (p: Project) => void; onEdit: (p: Project) => void }) {
  const { projects, arrange } = useArrange();
  const i = projects.findIndex((p) => p.name === section.project);
  const p = projects[i]!;
  const item = (name: string, icon: typeof Add01Icon, go: () => void, more: { disabled?: boolean; danger?: boolean } = {}) => (
    <ContextMenu.Item className="menu-item" disabled={more.disabled} data-danger={more.danger || undefined} onSelect={go}><Icon i={icon} /><span className="flex-1">{name}</span></ContextMenu.Item>
  );
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>
        <button type="button" className="part-head" aria-expanded={!folded} title={p.folder ? shortPath(p.folder) : undefined} onClick={onFold}>
          <Icon i={ArrowRight01Icon} size={16} /><span className="cut" dir="auto">{p.name}</span><small className="tabular-nums">{section.rows.length || ""}</small>
        </button>
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content className="menu z-50 w-60" aria-label={t.projectMenu(p.name)}>
          {item(t.newSessionHere, Add01Icon, () => onNew(p))}
          {item(t.editProject, PencilEdit02Icon, () => onEdit(p))}
          {item(t.moveUp, ArrowUp01Icon, () => arrange({ do: "move_project", project: p.name, by: -1 }), { disabled: i === 0 })}
          {item(t.moveDown, ArrowDown01Icon, () => arrange({ do: "move_project", project: p.name, by: 1 }), { disabled: i === projects.length - 1 })}
          <ContextMenu.Separator className="menu-line" />
          {item(t.removeProject, Delete02Icon, () => arrange({ do: "remove_project", project: p.name }), { danger: true })}
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}
