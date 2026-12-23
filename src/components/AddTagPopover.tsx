import { RefObject, useRef, useState } from "react";
import { useClickOutside } from "../hooks/useClickOutside";
import { useEscapeClose } from "../hooks/useEscapeClose";
import { TagWithUsage } from "../lib/api";
import { TagAssignPicker } from "./TagAssignPicker";

type Props = {
  tags: TagWithUsage[];
  onSave: (tagIds: number[]) => Promise<void>;
  onCreate: (name: string) => Promise<TagWithUsage>;
  onClose: () => void;
  /** Chip que abre/fecha o popover — mousedown nele não conta como "clique fora". */
  anchorRef: RefObject<HTMLElement | null>;
};

/**
 * Popover do chip "+ Adicionar tag" (lançamento sem tag em Movimentações): escolhe
 * tags (ou cria uma na hora) e salva só as tags daquele lançamento.
 */
export function AddTagPopover({ tags, onSave, onCreate, onClose, anchorRef }: Props) {
  const [selected, setSelected] = useState<number[]>([]);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useClickOutside(ref, true, onClose, anchorRef);
  useEscapeClose(true, onClose);

  async function save() {
    if (selected.length === 0) return;
    setSaving(true);
    setError(null);
    try {
      await onSave(selected);
      onClose();
    } catch (err) {
      setError(typeof err === "string" && err ? err : "Não foi possível salvar as tags.");
      setSaving(false);
    }
  }

  return (
    <div
      ref={ref}
      className="absolute right-0 top-full z-30 mt-1 flex w-80 max-w-[90vw] flex-col gap-3 rounded-xl border border-theme-border bg-theme-raised p-3 shadow-xl"
      onClick={(e) => e.stopPropagation()}
    >
      <span className="font-mono text-[10px] uppercase tracking-wide text-theme-4">Tags deste lançamento</span>
      <TagAssignPicker
        tags={tags}
        selected={selected}
        onToggle={(id) => setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]))}
        onCreate={onCreate}
      />
      {error && <div className="text-xs text-rose-400">{error}</div>}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onClose} className="rounded-lg px-3 py-1.5 text-xs text-theme-4 hover:text-theme-1">
          Cancelar
        </button>
        <button
          type="button"
          onClick={save}
          disabled={saving || selected.length === 0}
          className="rounded-lg bg-gradient-to-br from-violet-700 to-violet-400 px-3 py-1.5 text-xs font-bold text-theme-bg transition hover:brightness-110 disabled:opacity-50 disabled:hover:brightness-100"
        >
          Salvar
        </button>
      </div>
    </div>
  );
}
