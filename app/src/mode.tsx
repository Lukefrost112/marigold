import { ArrowDown01Icon, Tick02Icon } from "@hugeicons/core-free-icons";
import { DropdownMenu } from "radix-ui";
import { t } from "./words";
import type { Mode, Row } from "./types";
import { cn, Icon } from "./ui";

const ALL: Mode[] = ["manual", "edits", "plan", "auto"], CHATGPT: Mode[] = ["default", "plan"];

/** What the agent may do without asking, beside where you write. `mode` null: its screen doesn't say. The two that ask for
 *  nothing at all are named when it is in them, and not offered. */
export function ModePick({ row, mode, busy, disabled, onPick, onClosed, only = row.agent === "chatgpt" ? CHATGPT : ALL }: { only?: Mode[]; row: Row; mode: Mode | null; busy: boolean; disabled: boolean; onPick: (to: Mode) => void; onClosed: () => void }) {
  const list = mode && !only.includes(mode) ? [...only, mode] : only;
  const name = mode ? t.modes[mode].name : t.mode;
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger className={cn("mode", busy && "busy")} disabled={disabled} aria-label={mode ? t.modeNow(name) : t.modeUnknown} title={disabled ? t.modeLater : t.modeHow}>
        <span>{name}</span><Icon i={ArrowDown01Icon} size={16} />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content side="top" align="end" sideOffset={8} collisionPadding={8} className="menu grows z-50 w-80" onCloseAutoFocus={(e) => (e.preventDefault(), onClosed())}>
          <DropdownMenu.RadioGroup value={mode ?? ""} onValueChange={(m) => onPick(m as Mode)}>
            {list.map((m) => (
              <DropdownMenu.RadioItem key={m} value={m} className="menu-item">
                <span className="flex-1"><span className="block">{t.modes[m].name}</span><small>{m === "auto" && row.agent === "gemini" ? t.autoGemini : t.modes[m].what}</small></span>
                <DropdownMenu.ItemIndicator><Icon i={Tick02Icon} size={18} /></DropdownMenu.ItemIndicator>
              </DropdownMenu.RadioItem>
            ))}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
