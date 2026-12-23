import { FormEvent, useEffect, useRef, useState } from "react";
import { useEscapeClose } from "../hooks/useEscapeClose";
import { Target, TargetKind } from "../lib/api";
import { defaultTargetIcon, TARGET_ICONS } from "../lib/targets";
import { ConfirmModal } from "./ConfirmModal";
import { MoneyInput } from "./MoneyInput";

type Props = {
  open: boolean;
  kind: TargetKind;
  editing: Target | null;
  onClose: () => void;
  onSubmit: (data: TargetFormData) => Promise<void>;
};

export type TargetFormData = { name: string; targetValue: number; icon: string | null };

export const TARGET_NAME_MAX = 40;

export function TargetModal({ open, kind, editing, onClose, onSubmit }: Props) {
  const [name, setName] = useState("");
  const [value, setValue] = useState(0);
  const [icon, setIcon] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmingClose, setConfirmingClose] = useState(false);

  const initialRef = useRef<{ name: string; value: number; icon: string | null }>({ name: "", value: 0, icon: null });

  useEffect(() => {
    if (!open) return;
    const initial = { name: editing?.name ?? "", value: editing?.targetValue ?? 0, icon: editing?.icon ?? null };
    initialRef.current = initial;
    setName(initial.name);
    setValue(initial.value);
    setIcon(initial.icon);
    setError(null);
    setConfirmingClose(false);
  }, [open, editing]);

  const dirty = name !== initialRef.current.name || value !== initialRef.current.value || icon !== initialRef.current.icon;

  function attemptClose() {
    if (dirty) {
      setConfirmingClose(true);
    } else {
      onClose();
    }
  }

  useEscapeClose(open, attemptClose);

  if (!open) return null;

  const title = kind === "goal" ? (editing ? "Editar meta" : "Nova meta") : editing ? "Editar compra futura" : "Nova compra futura";

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!name.trim() || value <= 0) {
      setError("Preencha nome e valor corretamente.");
      return;
    }
    setSaving(true);
    try {
      await onSubmit({ name: name.trim(), targetValue: value, icon });
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : "Não foi possível salvar.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-5 backdrop-blur-sm" onClick={attemptClose}>
      <div className="w-full max-w-[420px] rounded-2xl border border-violet-400/20 bg-theme-surface p-7" onClick={(e) => e.stopPropagation()}>
        <div className="mb-5 flex items-center justify-between">
          <h3 className="text-lg font-semibold text-theme-1">{title}</h3>
          <button
            type="button"
            onClick={attemptClose}
            aria-label="Fechar"
            className="grid h-9 w-9 place-items-center rounded-lg text-theme-4 hover:bg-theme-hover hover:text-theme-1"
          >
            ✕
          </button>
        </div>
        <form onSubmit={handleSubmit} className="flex flex-col gap-4">
          <label className="flex flex-col gap-1.5">
            <span className="font-mono text-xs uppercase tracking-wide text-theme-3">Nome</span>
            <input
              autoFocus
              autoComplete="off"
              maxLength={TARGET_NAME_MAX}
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={kind === "goal" ? "Ex: Apartamento" : "Ex: Notebook novo"}
              className="rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 text-sm text-theme-1 outline-none focus:border-violet-400"
            />
          </label>
          <label className="flex flex-col gap-1.5">
            <span className="font-mono text-xs uppercase tracking-wide text-theme-3">Valor (R$)</span>
            <MoneyInput value={value} onChange={setValue} />
          </label>
          <div className="flex flex-col gap-1.5">
            <span className="font-mono text-xs uppercase tracking-wide text-theme-3">
              Ícone <span className="normal-case tracking-normal text-theme-4">(sem escolha: {defaultTargetIcon(kind)})</span>
            </span>
            <div className="grid grid-cols-6 gap-2">
              {TARGET_ICONS.map((i) => (
                <button
                  key={i}
                  type="button"
                  // clicar no já escolhido volta pro ícone padrão do tipo
                  onClick={() => setIcon(i === icon ? null : i)}
                  aria-pressed={i === icon}
                  aria-label={`Ícone ${i}`}
                  className={`aspect-square rounded-xl border text-[22px] hover:border-violet-400 ${
                    i === icon ? "border-violet-400 bg-theme-hover" : "border-theme-border bg-theme-bg"
                  }`}
                >
                  {i}
                </button>
              ))}
            </div>
          </div>
          {error && <div className="text-sm text-rose-400">{error}</div>}
          <button
            type="submit"
            disabled={saving}
            className="mt-1.5 rounded-xl bg-gradient-to-br from-violet-700 to-violet-400 py-3 text-sm font-bold text-theme-bg transition hover:brightness-110 disabled:opacity-60 disabled:hover:brightness-100"
          >
            Salvar
          </button>
        </form>
      </div>

      <ConfirmModal
        open={confirmingClose}
        title="Sair sem salvar?"
        message="As alterações feitas serão perdidas."
        confirmLabel="Sair sem salvar"
        cancelLabel="Continuar editando"
        danger
        onConfirm={onClose}
        onCancel={() => setConfirmingClose(false)}
      />
    </div>
  );
}
