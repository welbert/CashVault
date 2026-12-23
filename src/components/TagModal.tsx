import { FormEvent, useEffect, useRef, useState } from "react";
import { useEscapeClose } from "../hooks/useEscapeClose";
import { TagWithUsage } from "../lib/api";
import { DEFAULT_TAG_COLOR, DEFAULT_TAG_ICON, TAG_COLOR_KEYS, TAG_COLOR_STYLES, TAG_ICONS, TagColor, tagColorStyle } from "../lib/tagColors";
import { ConfirmModal } from "./ConfirmModal";

export type TagFormData = { name: string; icon: string | null; color: TagColor };

type Props = {
  open: boolean;
  editing: TagWithUsage | null;
  /** Tags do perfil, pra checar nome repetido antes de chamar o backend. */
  existing: TagWithUsage[];
  onClose: () => void;
  /** Rejeita com a mensagem do backend (ex.: nome repetido) — mostrada no lugar do erro. */
  onSubmit: (data: TagFormData) => Promise<void>;
};

export const TAG_NAME_MAX = 30;

function asTagColor(color: string | undefined): TagColor {
  return (TAG_COLOR_KEYS as readonly string[]).includes(color ?? "") ? (color as TagColor) : DEFAULT_TAG_COLOR;
}

/** Círculo colorido com o ícone da tag — usado nos cards da página Tags, na janela de tag e em Movimentações. */
export function TagIcon({ icon, color, size = "md" }: { icon: string | null; color: string | null; size?: "xs" | "sm" | "md" }) {
  const dims = size === "xs" ? "h-6 w-6 text-xs" : size === "sm" ? "h-9 w-9 text-lg" : "h-[46px] w-[46px] text-[21px]";
  return (
    <span className={`grid shrink-0 place-items-center rounded-full ${dims} ${tagColorStyle(color).circle}`} aria-hidden="true">
      {icon || DEFAULT_TAG_ICON}
    </span>
  );
}

/** Janela "Nova tag" / "Editar tag": nome, ícone (abre a grade de ícones) e cor. */
export function TagModal({ open, editing, existing, onClose, onSubmit }: Props) {
  const [name, setName] = useState("");
  const [icon, setIcon] = useState<string | null>(null);
  const [color, setColor] = useState<TagColor>(DEFAULT_TAG_COLOR);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [pickingIcon, setPickingIcon] = useState(false);
  const [confirmingClose, setConfirmingClose] = useState(false);

  const initialRef = useRef<TagFormData>({ name: "", icon: null, color: DEFAULT_TAG_COLOR });

  useEffect(() => {
    if (!open) return;
    const initial: TagFormData = {
      name: editing?.name ?? "",
      icon: editing?.icon ?? null,
      color: asTagColor(editing?.color),
    };
    initialRef.current = initial;
    setName(initial.name);
    setIcon(initial.icon);
    setColor(initial.color);
    setError(null);
    setPickingIcon(false);
    setConfirmingClose(false);
  }, [open, editing]);

  const dirty = name !== initialRef.current.name || icon !== initialRef.current.icon || color !== initialRef.current.color;

  function attemptClose() {
    if (dirty) setConfirmingClose(true);
    else onClose();
  }

  useEscapeClose(open && !pickingIcon, attemptClose);
  useEscapeClose(open && pickingIcon, () => setPickingIcon(false));

  if (!open) return null;

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) {
      setError("Informe o nome da tag.");
      return;
    }
    // Mesma regra do backend (tags.rs): sem diferenciar maiúsculas, ignorando a
    // própria tag, e só se o nome mudou (pares antigos "Lazer"/"lazer" ainda editam ícone/cor).
    const lower = trimmed.toLocaleLowerCase("pt-BR");
    const nameChanged = trimmed !== editing?.name;
    if (nameChanged && existing.some((t) => t.id !== editing?.id && t.name.toLocaleLowerCase("pt-BR") === lower)) {
      setError("Já existe uma tag com esse nome.");
      return;
    }
    setSaving(true);
    try {
      await onSubmit({ name: trimmed, icon, color });
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : "Não foi possível salvar a tag.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-5 backdrop-blur-sm" onClick={attemptClose}>
      <div className="w-full max-w-[440px] rounded-2xl border border-violet-400/20 bg-theme-surface p-7" onClick={(e) => e.stopPropagation()}>
        <div className="mb-1 flex items-center justify-between">
          <h3 className="text-lg font-semibold text-theme-1">{editing ? "Editar tag" : "Nova tag"}</h3>
          <button
            type="button"
            onClick={attemptClose}
            aria-label="Fechar"
            className="grid h-9 w-9 place-items-center rounded-lg text-theme-4 hover:bg-theme-hover hover:text-theme-1"
          >
            ✕
          </button>
        </div>
        <form onSubmit={handleSubmit} className="flex flex-col">
          <label htmlFor="tag-name" className="mb-2 mt-4 font-mono text-xs uppercase tracking-wide text-theme-3">
            Nome
          </label>
          <input
            id="tag-name"
            autoFocus
            autoComplete="off"
            maxLength={TAG_NAME_MAX}
            value={name}
            onChange={(e) => {
              setName(e.target.value);
              setError(null);
            }}
            placeholder="Ex: Mercado"
            className="rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 text-sm text-theme-1 outline-none focus:border-violet-400"
          />
          <div role="alert" className="mt-1.5 min-h-4 text-xs text-rose-400">
            {error}
          </div>

          <span className="mb-2 mt-3 font-mono text-xs uppercase tracking-wide text-theme-3">Ícone</span>
          <button
            type="button"
            onClick={() => setPickingIcon(true)}
            className="flex w-full items-center gap-3.5 rounded-xl border border-theme-border bg-theme-bg px-3.5 py-2.5 text-left hover:border-violet-400"
          >
            <TagIcon icon={icon} color={color} size="sm" />
            <span className="text-sm font-semibold text-theme-1">Selecionar ícone</span>
            <span className="ml-auto text-theme-4">›</span>
          </button>

          <span className="mb-2 mt-5 font-mono text-xs uppercase tracking-wide text-theme-3">Cor</span>
          <div className="flex flex-wrap gap-2.5">
            {TAG_COLOR_KEYS.map((key) => (
              <button
                key={key}
                type="button"
                onClick={() => setColor(key)}
                aria-pressed={key === color}
                aria-label={`Cor ${TAG_COLOR_STYLES[key].label}`}
                title={TAG_COLOR_STYLES[key].label}
                className={`h-[30px] w-[30px] rounded-full transition hover:scale-110 ${TAG_COLOR_STYLES[key].swatch} ${
                  key === color ? "ring-2 ring-theme-1 ring-offset-2 ring-offset-theme-surface" : ""
                }`}
              />
            ))}
          </div>

          <button
            type="submit"
            disabled={saving}
            className="mt-6 rounded-xl bg-gradient-to-br from-violet-700 to-violet-400 py-3 text-sm font-bold text-theme-bg transition hover:brightness-110 disabled:opacity-60 disabled:hover:brightness-100"
          >
            Salvar
          </button>
        </form>
      </div>

      {pickingIcon && (
        <div
          className="fixed inset-0 z-[60] flex items-center justify-center bg-black/70 p-5 backdrop-blur-sm"
          onClick={(e) => {
            e.stopPropagation();
            setPickingIcon(false);
          }}
        >
          <div className="w-full max-w-[440px] rounded-2xl border border-theme-border bg-theme-surface p-7" onClick={(e) => e.stopPropagation()}>
            <div className="flex items-center justify-between">
              <h3 className="text-lg font-semibold text-theme-1">Escolher ícone</h3>
              <button
                type="button"
                onClick={() => setPickingIcon(false)}
                aria-label="Fechar"
                className="grid h-9 w-9 place-items-center rounded-lg text-theme-4 hover:bg-theme-hover hover:text-theme-1"
              >
                ✕
              </button>
            </div>
            <div className="mt-3.5 grid max-h-[300px] grid-cols-6 gap-2 overflow-y-auto p-0.5">
              {TAG_ICONS.map((i) => (
                <button
                  key={i}
                  type="button"
                  onClick={() => {
                    setIcon(i);
                    setPickingIcon(false);
                  }}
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
        </div>
      )}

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
