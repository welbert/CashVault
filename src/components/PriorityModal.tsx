import { useEffect, useRef, useState } from "react";
import { useEscapeClose } from "../hooks/useEscapeClose";
import { Target } from "../lib/api";
import { fmt } from "../lib/format";
import { targetIcon } from "../lib/targets";
import { ConfirmModal } from "./ConfirmModal";

type Props = {
  open: boolean;
  /** Itens ativos (metas + compras não concluídas) na ordem atual da fila. */
  queue: Target[];
  onClose: () => void;
  /** Rejeita com a mensagem do backend — mostrada na janela. */
  onSubmit: (orderedIds: number[]) => Promise<void>;
};

/**
 * "Ordenar prioridades": uma lista só com metas e compras, arrastável (drag-and-drop
 * HTML5) e com botões ↑/↓ como alternativa acessível. Só grava ao confirmar.
 */
export function PriorityModal({ open, queue, onClose, onSubmit }: Props) {
  const [items, setItems] = useState<Target[]>([]);
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmingClose, setConfirmingClose] = useState(false);
  const initialRef = useRef<number[]>([]);

  useEffect(() => {
    if (!open) return;
    initialRef.current = queue.map((t) => t.id);
    setItems(queue);
    setDragIndex(null);
    setError(null);
    setConfirmingClose(false);
  }, [open, queue]);

  const dirty = items.some((t, i) => t.id !== initialRef.current[i]);

  function attemptClose() {
    if (dirty) setConfirmingClose(true);
    else onClose();
  }

  useEscapeClose(open, attemptClose);

  if (!open) return null;

  function move(from: number, to: number) {
    if (to < 0 || to >= items.length || from === to) return;
    setItems((prev) => {
      const next = [...prev];
      const [moved] = next.splice(from, 1);
      next.splice(to, 0, moved);
      return next;
    });
  }

  async function handleSave() {
    setSaving(true);
    try {
      await onSubmit(items.map((t) => t.id));
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : "Não foi possível salvar a ordem.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-5 backdrop-blur-sm" onClick={attemptClose}>
      <div className="flex max-h-[85vh] w-full max-w-[480px] flex-col rounded-2xl border border-violet-400/20 bg-theme-surface p-7" onClick={(e) => e.stopPropagation()}>
        <div className="mb-1 flex items-center justify-between">
          <h3 className="text-lg font-semibold text-theme-1">Ordenar prioridades</h3>
          <button
            type="button"
            onClick={attemptClose}
            aria-label="Fechar"
            className="grid h-9 w-9 place-items-center rounded-lg text-theme-4 hover:bg-theme-hover hover:text-theme-1"
          >
            ✕
          </button>
        </div>
        <p className="mb-4 text-xs text-theme-3">
          O saldo cobre primeiro o item #1; o que sobrar vai para o #2, e assim por diante. Arraste ou use as setas para mudar a ordem.
          Compras concluídas ficam fora da fila.
        </p>

        {items.length === 0 ? (
          <div className="py-6 text-center text-sm text-theme-4">Nenhuma meta ou compra ativa.</div>
        ) : (
          <ol className="flex flex-col gap-2 overflow-y-auto">
            {items.map((t, i) => (
              <li
                key={t.id}
                draggable
                onDragStart={(e) => {
                  setDragIndex(i);
                  e.dataTransfer.effectAllowed = "move";
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  if (dragIndex !== null && dragIndex !== i) {
                    move(dragIndex, i);
                    setDragIndex(i);
                  }
                }}
                onDragEnd={() => setDragIndex(null)}
                className={`flex cursor-grab items-center gap-3 rounded-xl border bg-theme-bg px-3 py-2.5 hover:border-violet-400 ${
                  dragIndex === i ? "border-violet-400 opacity-60" : "border-theme-border"
                }`}
              >
                <span className="w-7 shrink-0 font-mono text-xs font-bold text-violet-300">#{i + 1}</span>
                <span className="text-xl" aria-hidden="true">
                  {targetIcon(t)}
                </span>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm font-semibold text-theme-1">{t.name}</div>
                  <div className="text-xs text-theme-3">
                    {t.kind === "goal" ? "Meta" : "Compra"} · {fmt(t.targetValue)}
                  </div>
                </div>
                <div className="flex shrink-0 gap-1">
                  <button
                    type="button"
                    onClick={() => move(i, i - 1)}
                    disabled={i === 0}
                    aria-label={`Subir ${t.name}`}
                    className="grid h-7 w-7 place-items-center rounded-lg text-theme-3 hover:bg-theme-hover hover:text-theme-1 disabled:opacity-30 disabled:hover:bg-transparent"
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    onClick={() => move(i, i + 1)}
                    disabled={i === items.length - 1}
                    aria-label={`Descer ${t.name}`}
                    className="grid h-7 w-7 place-items-center rounded-lg text-theme-3 hover:bg-theme-hover hover:text-theme-1 disabled:opacity-30 disabled:hover:bg-transparent"
                  >
                    ↓
                  </button>
                </div>
              </li>
            ))}
          </ol>
        )}

        {error && (
          <div role="alert" className="mt-3 text-sm text-rose-400">
            {error}
          </div>
        )}

        <div className="mt-5 flex gap-2.5">
          <button
            type="button"
            onClick={attemptClose}
            className="flex-1 rounded-xl border border-theme-border py-3 text-sm font-semibold text-theme-2 hover:border-violet-400 hover:text-theme-1"
          >
            Cancelar
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={saving || !dirty}
            className="flex-1 rounded-xl bg-gradient-to-br from-violet-700 to-violet-400 py-3 text-sm font-bold text-theme-bg transition hover:brightness-110 disabled:opacity-60 disabled:hover:brightness-100"
          >
            Salvar ordem
          </button>
        </div>
      </div>

      <ConfirmModal
        open={confirmingClose}
        title="Sair sem salvar?"
        message="A nova ordem será perdida."
        confirmLabel="Sair sem salvar"
        cancelLabel="Continuar editando"
        danger
        onConfirm={onClose}
        onCancel={() => setConfirmingClose(false)}
      />
    </div>
  );
}
