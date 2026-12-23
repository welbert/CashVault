import { useRef, useState } from "react";
import { useClickOutside } from "../hooks/useClickOutside";
import { useEscapeClose } from "../hooks/useEscapeClose";
import { TagWithUsage } from "../lib/api";
import { TagIcon } from "./TagModal";

type Props = {
  tags: TagWithUsage[];
  selectedIds: number[];
  noTag: boolean;
  onToggleTag: (id: number) => void;
  onToggleNoTag: () => void;
  onClear: () => void;
};

/**
 * Filtro por tag de Movimentações: lista suspensa com várias tags marcáveis (casa
 * QUALQUER uma — OR) e a opção "Sem tag" (lançamentos sem nenhuma tag).
 */
export function TagFilterPopover({ tags, selectedIds, noTag, onToggleTag, onToggleNoTag, onClear }: Props) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const count = selectedIds.length + (noTag ? 1 : 0);

  useClickOutside(ref, open, () => setOpen(false));
  useEscapeClose(open, () => setOpen(false));

  const sorted = [...tags].sort((a, b) => a.name.localeCompare(b.name, "pt-BR"));
  const optionClass = "flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left text-sm text-theme-2 hover:bg-theme-hover";

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className={`flex h-10 items-center gap-2 rounded-full border bg-theme-surface px-4 text-sm transition-colors hover:border-violet-400 ${
          count > 0 ? "border-violet-400/60 text-theme-1" : "border-theme-border text-theme-3"
        }`}
      >
        <span aria-hidden="true">🏷️</span>
        {count > 0 ? `Tags · ${count}` : "Filtrar por tag"}
        <span aria-hidden="true" className="text-[10px] text-theme-4">▾</span>
      </button>
      {open && (
        <div className="absolute right-0 z-30 mt-2 flex max-h-80 w-64 flex-col rounded-xl border border-theme-border bg-theme-raised p-2 shadow-xl">
          <div className="mb-1 flex items-center justify-between px-2 py-1">
            <span className="font-mono text-[10px] uppercase tracking-wide text-theme-4">Qualquer uma das marcadas</span>
            {count > 0 && (
              <button type="button" onClick={onClear} className="text-xs text-theme-4 underline hover:text-violet-300">
                limpar
              </button>
            )}
          </div>
          <div className="min-h-0 overflow-y-auto">
            <button type="button" onClick={onToggleNoTag} className={optionClass}>
              <input type="checkbox" readOnly checked={noTag} tabIndex={-1} className="pointer-events-none h-3.5 w-3.5 accent-violet-500" />
              <span className="grid h-6 w-6 place-items-center rounded-full bg-amber-500/15 text-xs text-amber-400" aria-hidden="true">
                ?
              </span>
              Sem tag
            </button>
            {sorted.map((tag) => (
              <button key={tag.id} type="button" onClick={() => onToggleTag(tag.id)} className={optionClass}>
                <input
                  type="checkbox"
                  readOnly
                  checked={selectedIds.includes(tag.id)}
                  tabIndex={-1}
                  className="pointer-events-none h-3.5 w-3.5 accent-violet-500"
                />
                <TagIcon icon={tag.icon} color={tag.color} size="xs" />
                <span className="truncate">{tag.name}</span>
              </button>
            ))}
            {sorted.length === 0 && <div className="px-2 py-1.5 text-xs text-theme-4">Nenhuma tag cadastrada.</div>}
          </div>
        </div>
      )}
    </div>
  );
}
