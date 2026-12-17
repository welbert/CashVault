import { useEffect, useState } from "react";
import { useToast } from "../context/ToastContext";
import { useEscapeClose } from "../hooks/useEscapeClose";
import { api, Invoice, TagWithUsage } from "../lib/api";
import { fmt, fmtDate } from "../lib/format";
import { checkInvoice, formatParcela, InvoiceFormState, sameInvoiceState, stateFromInvoice, toInvoiceInput } from "../lib/invoice";
import { logger } from "../logger";
import { ConfirmModal } from "./ConfirmModal";
import { InvoiceFields } from "./InvoiceFields";

type Props = {
  invoiceId: number | null;
  availableTags: TagWithUsage[];
  onCreateTag: (name: string) => Promise<TagWithUsage>;
  onClose: () => void;
  /** Chamado depois de editar/excluir a fatura (recarregar a tela). */
  onChanged: () => Promise<void>;
};

/**
 * Visualização de uma fatura registrada (aberta a partir de qualquer item dela
 * nas listas de lançamentos). Itens não se editam/removem isoladamente — só a
 * fatura inteira, que troca todos os itens de uma vez (mesma validação da criação).
 */
export function InvoiceModal({ invoiceId, availableTags, onCreateTag, onClose, onChanged }: Props) {
  const toast = useToast();
  const [invoice, setInvoice] = useState<Invoice | null>(null);
  const [loading, setLoading] = useState(true);
  const [editState, setEditState] = useState<InvoiceFormState | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  // Intenção por trás do "Descartar alterações?": fechar o modal (Esc/✕/fundo) ou só sair do modo edição.
  const [confirmingDiscard, setConfirmingDiscard] = useState<"close" | "cancelEdit" | null>(null);

  useEffect(() => {
    if (!invoiceId) return;
    setLoading(true);
    setInvoice(null);
    setEditState(null);
    setError(null);
    api.invoices
      .get(invoiceId)
      .then(setInvoice)
      .catch((err) => {
        logger.error("falha ao carregar fatura", err);
        setError("Não foi possível carregar a fatura.");
      })
      .finally(() => setLoading(false));
  }, [invoiceId]);

  const editDirty = !!editState && !!invoice && !sameInvoiceState(editState, stateFromInvoice(invoice));

  function attemptClose() {
    if (editDirty) setConfirmingDiscard("close");
    else onClose();
  }

  useEscapeClose(!!invoiceId && !confirmingDelete && confirmingDiscard === null, attemptClose);

  if (!invoiceId) return null;

  async function handleSave() {
    if (!invoice || !editState || !checkInvoice(editState).canSubmit) return;
    setSaving(true);
    setError(null);
    try {
      await api.invoices.update(invoice.id, toInvoiceInput(editState));
      const fresh = await api.invoices.get(invoice.id);
      setInvoice(fresh);
      setEditState(null);
      toast.show("Fatura atualizada.", "success");
      await onChanged();
    } catch (err) {
      logger.error("falha ao atualizar fatura", err);
      setError(typeof err === "string" ? err : "Não foi possível salvar a fatura.");
    } finally {
      setSaving(false);
    }
  }

  async function confirmDelete() {
    if (!invoice) return;
    setConfirmingDelete(false);
    try {
      await api.invoices.delete(invoice.id);
      toast.show("Fatura excluída.", "success");
      await onChanged();
      onClose();
    } catch (err) {
      logger.error("falha ao excluir fatura", err);
      setError("Não foi possível excluir a fatura.");
    }
  }

  const fixedTotal = invoice?.items.filter((it) => it.isFixed).reduce((s, it) => s + it.amount, 0) ?? 0;
  const variableTotal = invoice?.items.filter((it) => !it.isFixed).reduce((s, it) => s + it.amount, 0) ?? 0;
  const canSave = !!editState && checkInvoice(editState).canSubmit;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-5 backdrop-blur-sm" onClick={attemptClose}>
      <div
        className="max-h-[92vh] w-full max-w-xl overflow-y-auto rounded-2xl border border-violet-400/20 bg-theme-surface p-7"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-5 flex items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="font-mono text-xs uppercase tracking-wide text-violet-300">{editState ? "Editar fatura" : "Fatura"}</div>
            <h3 className="truncate text-lg font-semibold text-theme-1">{invoice?.name ?? "Fatura"}</h3>
          </div>
          <button onClick={attemptClose} className="text-theme-4 hover:text-theme-1">
            ✕
          </button>
        </div>

        {loading && <div className="py-4 text-center text-sm text-theme-4">Carregando...</div>}

        {!loading && invoice && !editState && (
          <>
            <div className="mb-3 font-mono text-xs text-theme-3">Pagamento em {fmtDate(invoice.date)}/{invoice.date.slice(0, 4)}</div>
            <div className="flex max-h-96 flex-col divide-y divide-theme-border overflow-y-auto">
              {invoice.items.map((it) => (
                <div key={it.transactionId} className="flex items-center justify-between gap-3 py-2.5 text-sm">
                  <div className="flex min-w-0 flex-col gap-0.5">
                    <span className="truncate font-medium text-theme-1">
                      {it.name}
                      {it.installmentIndex != null && (
                        <span className="ml-1 font-mono text-[11px] text-theme-4">· {formatParcela(it.installmentIndex, it.installmentCount)}</span>
                      )}
                      {it.isFixed && (
                        <span className="ml-2 rounded-full bg-violet-500/15 px-2 py-0.5 font-mono text-[10px] uppercase text-violet-300">fixo</span>
                      )}
                    </span>
                    {it.tags.length > 0 && (
                      <div className="flex flex-wrap gap-1">
                        {it.tags.map((tag) => (
                          <span key={tag.id} className="rounded-full bg-theme-hover px-2 py-0.5 text-[10px] text-theme-3">
                            {tag.name}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                  <span className="shrink-0 font-mono font-semibold text-rose-400">{fmt(it.amount)}</span>
                </div>
              ))}
            </div>

            <div className="mt-4 flex flex-col gap-1.5 border-t border-theme-border pt-4 text-sm text-theme-3">
              <div className="flex justify-between">
                <span>Gastos fixos</span>
                <span className="font-mono text-theme-2">{fmt(fixedTotal)}</span>
              </div>
              <div className="flex justify-between">
                <span>Gastos variáveis</span>
                <span className="font-mono text-theme-2">{fmt(variableTotal)}</span>
              </div>
              <div className="mt-1 flex justify-between">
                <span>Total da fatura</span>
                <strong className="font-mono text-base text-theme-1">{fmt(invoice.total)}</strong>
              </div>
            </div>

            {error && <div className="mt-3 text-sm text-rose-400">{error}</div>}

            <div className="mt-4 flex gap-2">
              <button
                onClick={() => setEditState(stateFromInvoice(invoice))}
                className="flex-1 rounded-xl border border-violet-400/35 bg-theme-bg py-2.5 text-sm font-semibold text-violet-300 hover:bg-violet-500/10"
              >
                Editar fatura
              </button>
              <button
                onClick={() => setConfirmingDelete(true)}
                className="flex-1 rounded-xl border border-rose-500/30 bg-theme-bg py-2.5 text-sm font-semibold text-rose-400 hover:bg-rose-500/10"
              >
                Excluir fatura
              </button>
            </div>
          </>
        )}

        {!loading && invoice && editState && (
          <div className="flex flex-col gap-4">
            <InvoiceFields state={editState} onChange={setEditState} availableTags={availableTags} onCreateTag={onCreateTag} />
            {error && <div className="text-sm text-rose-400">{error}</div>}
            <button
              onClick={handleSave}
              disabled={saving || !canSave}
              className="rounded-xl bg-gradient-to-br from-violet-700 to-violet-400 py-3 text-sm font-bold text-theme-bg transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:brightness-100"
            >
              Salvar alterações
            </button>
            <button
              onClick={() => (editDirty ? setConfirmingDiscard("cancelEdit") : setEditState(null))}
              disabled={saving}
              className="rounded-xl border border-theme-border bg-theme-bg py-2.5 text-sm font-semibold text-theme-3 hover:border-violet-400 hover:text-theme-1 disabled:opacity-60"
            >
              Cancelar edição
            </button>
          </div>
        )}

        {!loading && !invoice && error && <div className="py-4 text-center text-sm text-rose-400">{error}</div>}
      </div>

      <ConfirmModal
        open={confirmingDelete}
        title="Excluir fatura"
        message={`Remover a fatura "${invoice?.name ?? ""}" e todos os ${invoice?.items.length ?? 0} lançamentos dela?`}
        confirmLabel="Excluir"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setConfirmingDelete(false)}
      />
      <ConfirmModal
        open={confirmingDiscard !== null}
        title="Descartar alterações?"
        message="As alterações feitas na fatura serão perdidas."
        confirmLabel="Descartar"
        cancelLabel="Continuar editando"
        danger
        onConfirm={() => {
          const intent = confirmingDiscard;
          setConfirmingDiscard(null);
          setEditState(null);
          if (intent === "close") onClose();
        }}
        onCancel={() => setConfirmingDiscard(null)}
      />
    </div>
  );
}
