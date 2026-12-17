import { useEffect, useRef, useState } from "react";
import { useToast } from "../context/ToastContext";
import { api, Card, TagWithUsage } from "../lib/api";
import { fmtDate } from "../lib/format";
import {
  checkInvoice,
  draftPayload,
  InvoiceFormState,
  sameInvoiceState,
  stateFromDraft,
  stateFromSuggestion,
  toInvoiceInput,
} from "../lib/invoice";
import { logger } from "../logger";
import { ConfirmModal } from "./ConfirmModal";
import { InvoiceFields } from "./InvoiceFields";

type Props = {
  profileId: number;
  defaultDate: string;
  availableTags: TagWithUsage[];
  onCreateTag: (name: string) => Promise<TagWithUsage>;
  /** Chamado depois de registrar a fatura (recarregar a tela e fechar o modal). */
  onRegistered: () => Promise<void>;
  onDirtyChange: (dirty: boolean) => void;
};

type Origin =
  | { kind: "empty" }
  | { kind: "draft"; updatedAt: string }
  | { kind: "suggestion"; sourceName: string; sourceDate: string; count: number };

/** `datetime('now')` do SQLite é UTC sem fuso ("2026-12-16 14:03:00"). */
function fmtSqliteUtc(value: string): string {
  const d = new Date(value.replace(" ", "T") + "Z");
  return Number.isNaN(d.getTime()) ? value : d.toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}

/**
 * Modo "Fatura" do modal Nova saída: carrega o cartão padrão do perfil, abre o
 * rascunho salvo dele (se houver) ou pré-preenche com a sugestão da fatura
 * anterior, e registra/salva rascunho. O cartão vem de `api.cards.getDefault` —
 * quando existir seletor de cartão, basta trocar de onde vem `card`.
 */
export function InvoiceCreatePanel({ profileId, defaultDate, availableTags, onCreateTag, onRegistered, onDirtyChange }: Props) {
  const toast = useToast();
  const [card, setCard] = useState<Card | null>(null);
  const [state, setState] = useState<InvoiceFormState | null>(null);
  const [origin, setOrigin] = useState<Origin>({ kind: "empty" });
  const [hasDraft, setHasDraft] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmingDiscard, setConfirmingDiscard] = useState(false);
  const baselineRef = useRef<InvoiceFormState | null>(null);

  async function loadFresh(c: Card) {
    const suggestion = await api.invoices.suggest(c.id);
    const fresh = stateFromSuggestion(suggestion, defaultDate);
    baselineRef.current = fresh;
    setState(fresh);
    setOrigin(
      suggestion && suggestion.items.length > 0
        ? { kind: "suggestion", sourceName: suggestion.sourceName, sourceDate: suggestion.sourceDate, count: suggestion.items.length }
        : { kind: "empty" },
    );
  }

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const c = await api.cards.getDefault(profileId);
        if (cancelled) return;
        setCard(c);
        const draft = await api.invoices.getDraft(c.id);
        if (cancelled) return;
        const fromDraft = draft ? stateFromDraft(draft.payload) : null;
        if (draft && fromDraft) {
          baselineRef.current = fromDraft;
          setState(fromDraft);
          setOrigin({ kind: "draft", updatedAt: draft.updatedAt });
          setHasDraft(true);
        } else {
          if (draft) logger.warn("rascunho de fatura ilegível, ignorado", draft.payload);
          setHasDraft(!!draft);
          await loadFresh(c);
        }
      } catch (err) {
        logger.error("falha ao carregar fatura", err);
        if (!cancelled) setError("Não foi possível carregar a fatura.");
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [profileId]);

  const dirty = !!state && !!baselineRef.current && !sameInvoiceState(state, baselineRef.current);
  useEffect(() => {
    onDirtyChange(dirty);
  }, [dirty, onDirtyChange]);

  if (!state || !card) {
    return <div className="py-6 text-center text-sm text-theme-4">{error ?? "Carregando..."}</div>;
  }

  const check = checkInvoice(state);

  async function handleRegister() {
    if (!card || !state || !check.canSubmit) return;
    setSaving(true);
    setError(null);
    try {
      await api.invoices.create(card.id, toInvoiceInput(state));
      onDirtyChange(false);
      toast.show("Fatura registrada.", "success");
      await onRegistered();
    } catch (err) {
      logger.error("falha ao registrar fatura", err);
      setError(typeof err === "string" ? err : "Não foi possível registrar a fatura.");
    } finally {
      setSaving(false);
    }
  }

  async function handleSaveDraft() {
    if (!card || !state) return;
    setSaving(true);
    setError(null);
    try {
      await api.invoices.saveDraft(card.id, draftPayload(state));
      baselineRef.current = state;
      setHasDraft(true);
      onDirtyChange(false);
      toast.show("Rascunho da fatura salvo.", "success");
    } catch (err) {
      logger.error("falha ao salvar rascunho da fatura", err);
      setError("Não foi possível salvar o rascunho.");
    } finally {
      setSaving(false);
    }
  }

  async function confirmDiscard() {
    if (!card) return;
    setConfirmingDiscard(false);
    try {
      await api.invoices.deleteDraft(card.id);
      setHasDraft(false);
      await loadFresh(card);
      toast.show("Rascunho descartado.", "success");
    } catch (err) {
      logger.error("falha ao descartar rascunho da fatura", err);
      setError("Não foi possível descartar o rascunho.");
    }
  }

  return (
    <div className="flex flex-col gap-4">
      {origin.kind === "draft" && (
        <div className="rounded-xl border border-violet-400/30 bg-violet-500/10 px-3.5 py-2.5 text-xs text-theme-2">
          Rascunho salvo em {fmtSqliteUtc(origin.updatedAt)} carregado.
        </div>
      )}
      {origin.kind === "suggestion" && (
        <div className="rounded-xl border border-violet-400/30 bg-violet-500/10 px-3.5 py-2.5 text-xs text-theme-2">
          {origin.count} item{origin.count === 1 ? "" : "s"} sugerido{origin.count === 1 ? "" : "s"} a partir da fatura anterior{" "}
          <strong className="text-violet-300">
            {origin.sourceName} ({fmtDate(origin.sourceDate)})
          </strong>
          : parcelas em andamento (já na parcela seguinte) e gastos fixos. Revise os valores, edite ou remova o que não se repete e
          informe o total da fatura nova.
        </div>
      )}

      <InvoiceFields state={state} onChange={setState} availableTags={availableTags} onCreateTag={onCreateTag} />

      {error && <div className="text-sm text-rose-400">{error}</div>}

      <button
        type="button"
        onClick={handleRegister}
        disabled={saving || !check.canSubmit}
        className="mt-1.5 rounded-xl bg-gradient-to-br from-rose-600 to-rose-400 py-3 text-sm font-bold text-theme-bg transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:brightness-100"
      >
        Registrar fatura
      </button>
      <div className="flex gap-2">
        <button
          type="button"
          onClick={handleSaveDraft}
          disabled={saving}
          className="flex-1 rounded-xl border border-theme-border bg-theme-bg py-2.5 text-sm font-semibold text-theme-3 hover:border-violet-400 hover:text-theme-1 disabled:opacity-60"
        >
          Salvar rascunho
        </button>
        {hasDraft && (
          <button
            type="button"
            onClick={() => setConfirmingDiscard(true)}
            disabled={saving}
            className="flex-1 rounded-xl border border-rose-500/30 bg-theme-bg py-2.5 text-sm font-semibold text-rose-400 hover:bg-rose-500/10 disabled:opacity-60"
          >
            Descartar rascunho
          </button>
        )}
      </div>

      <ConfirmModal
        open={confirmingDiscard}
        title="Descartar rascunho?"
        message="O rascunho salvo desta fatura será apagado. Esta ação não pode ser desfeita."
        confirmLabel="Descartar"
        danger
        onConfirm={confirmDiscard}
        onCancel={() => setConfirmingDiscard(false)}
      />
    </div>
  );
}
