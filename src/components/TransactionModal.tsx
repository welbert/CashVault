import { FormEvent, useEffect, useRef, useState } from "react";
import { useEscapeClose } from "../hooks/useEscapeClose";
import { TagWithUsage, Transaction, TransactionKind } from "../lib/api";
import { fmt } from "../lib/format";
import { typeLockReason } from "../lib/period";
import { ConfirmModal } from "./ConfirmModal";
import { InvoiceCreatePanel } from "./InvoiceCreatePanel";
import { MoneyInput } from "./MoneyInput";
import { TagAssignPicker } from "./TagAssignPicker";

type Props = {
  open: boolean;
  /** Perfil ativo — usado pelo modo "Fatura" (cartão padrão, rascunho, sugestão). */
  profileId: number;
  kind: TransactionKind;
  editing: Transaction | null;
  defaultDate: string;
  availableTags: TagWithUsage[];
  onClose: () => void;
  onCreate: (data: { name: string; date: string; amount: number; tagIds: number[] }) => Promise<void>;
  onCreateInstallments: (data: {
    name: string;
    firstDate: string;
    totalAmount: number;
    installmentCount: number;
    tagIds: number[];
  }) => Promise<void>;
  /** `kind` é o tipo escolhido no seletor Entrada/Saída da edição (igual ao original se não foi trocado). */
  onUpdate: (data: { kind: TransactionKind; name: string; date: string; amount: number; tagIds: number[] }) => Promise<void>;
  onRenameGroup: (groupId: number, name: string) => Promise<void>;
  onCreateTag: (name: string) => Promise<TagWithUsage>;
  /** Chamado depois de registrar uma fatura pelo modo "Fatura" (recarregar a tela). */
  onInvoiceSaved: () => Promise<void>;
  /** Botão "Excluir" na edição (Movimentações): o pai fecha este modal e abre a confirmação. */
  onDelete?: (t: Transaction) => void;
  /** Link "Ver parcelas" na edição de uma parcela. */
  onViewGroup?: (t: Transaction) => void;
};

type ExpenseMode = "simples" | "fatura";

export function TransactionModal({
  open,
  profileId,
  kind,
  editing,
  defaultDate,
  availableTags,
  onClose,
  onCreate,
  onCreateInstallments,
  onUpdate,
  onRenameGroup,
  onCreateTag,
  onInvoiceSaved,
  onDelete,
  onViewGroup,
}: Props) {
  const [name, setName] = useState("");
  const [date, setDate] = useState(defaultDate);
  const [amount, setAmount] = useState(0);
  const [payType, setPayType] = useState<"avista" | "parcelado">("avista");
  const [installments, setInstallments] = useState("2");
  const [renameWholeGroup, setRenameWholeGroup] = useState(true);
  const [tagIds, setTagIds] = useState<number[]>([]);
  // Tipo na edição (seletor Entrada/Saída); em "Nova entrada/saída" vale sempre `kind`.
  const [editKind, setEditKind] = useState<TransactionKind>(kind);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmingClose, setConfirmingClose] = useState(false);
  // Registrar uma saída simples fecha o modal e desmonta o painel Fatura: com fatura
  // digitada (não salva), pergunta antes em vez de perder o conteúdo em silêncio.
  const [confirmingDropInvoice, setConfirmingDropInvoice] = useState(false);
  // Modo "Fatura" só existe em Nova saída. O painel fica montado depois de aberto
  // uma vez (só escondido) pra não perder o que foi digitado ao alternar os modos.
  const [mode, setMode] = useState<ExpenseMode>("simples");
  const [invoiceOpened, setInvoiceOpened] = useState(false);
  const [invoiceDirty, setInvoiceDirty] = useState(false);

  const isEditingInstallment = !!editing?.installmentCount;

  const initialRef = useRef({
    name: "",
    date: defaultDate,
    amount: 0,
    payType: "avista" as "avista" | "parcelado",
    installments: "2",
    tagIds: [] as number[],
    kind: kind as TransactionKind,
  });

  useEffect(() => {
    if (!open) return;
    const initial = {
      name: editing?.name ?? "",
      date: editing?.date ?? defaultDate,
      amount: editing?.amount ?? 0,
      payType: (editing?.installmentCount ? "parcelado" : "avista") as "avista" | "parcelado",
      installments: editing?.installmentCount ? String(editing.installmentCount) : "2",
      tagIds: editing?.tags.map((t) => t.id) ?? [],
      kind: (editing?.type ?? kind) as TransactionKind,
    };
    initialRef.current = initial;
    setName(initial.name);
    setDate(initial.date);
    setAmount(initial.amount);
    setPayType(initial.payType);
    setInstallments(initial.installments);
    setRenameWholeGroup(true);
    setTagIds(initial.tagIds);
    setEditKind(initial.kind);
    setError(null);
    setConfirmingClose(false);
    setConfirmingDropInvoice(false);
    setMode("simples");
    setInvoiceOpened(false);
    setInvoiceDirty(false);
  }, [open, editing, defaultDate, kind]);

  function toggleTag(id: number) {
    setTagIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  }

  const simpleDirty =
    name !== initialRef.current.name ||
    date !== initialRef.current.date ||
    amount !== initialRef.current.amount ||
    payType !== initialRef.current.payType ||
    installments !== initialRef.current.installments ||
    editKind !== initialRef.current.kind ||
    tagIds.length !== initialRef.current.tagIds.length ||
    tagIds.some((id) => !initialRef.current.tagIds.includes(id));
  const dirty = simpleDirty || invoiceDirty;

  function attemptClose() {
    if (dirty) {
      setConfirmingClose(true);
    } else {
      onClose();
    }
  }

  useEscapeClose(open, attemptClose);

  if (!open) return null;

  const effectiveKind = editing ? editKind : kind;
  const isExpense = effectiveKind === "out";
  const lockReason = editing ? typeLockReason(editing) : null;
  const canUseInvoice = isExpense && !editing;
  const isInvoice = canUseInvoice && mode === "fatura";

  function switchMode(next: ExpenseMode) {
    setMode(next);
    if (next === "fatura") setInvoiceOpened(true);
  }
  const title = editing ? `Editar ${isExpense ? "saída" : "entrada"}` : `Nova ${isExpense ? "saída" : "entrada"}`;
  const installmentCountValue = parseInt(installments, 10);
  const perInstallment = payType === "parcelado" && amount > 0 && installmentCountValue > 0 ? amount / installmentCountValue : 0;

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!name.trim() || !date || amount <= 0) {
      setError("Preencha nome, data e valor corretamente.");
      return;
    }
    if (canUseInvoice && invoiceDirty) {
      setConfirmingDropInvoice(true);
      return;
    }
    await save();
  }

  async function save() {
    setSaving(true);
    try {
      if (editing) {
        await onUpdate({ kind: editKind, name: name.trim(), date, amount, tagIds });
        if (isEditingInstallment && renameWholeGroup && editing.installmentGroupId) {
          await onRenameGroup(editing.installmentGroupId, name.trim());
        }
      } else if (isExpense && payType === "parcelado") {
        if (installmentCountValue < 2) {
          setError("Número de parcelas deve ser 2 ou mais.");
          setSaving(false);
          return;
        }
        await onCreateInstallments({
          name: name.trim(),
          firstDate: date,
          totalAmount: amount,
          installmentCount: installmentCountValue,
          tagIds,
        });
      } else {
        await onCreate({ name: name.trim(), date, amount, tagIds });
      }
      onClose();
    } catch (err) {
      // o backend devolve a mensagem pronta (ex.: troca de tipo bloqueada)
      setError(typeof err === "string" && err ? err : "Não foi possível salvar.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-5 backdrop-blur-sm" onClick={attemptClose}>
      <div
        className={`max-h-[92vh] w-full overflow-y-auto rounded-2xl border border-violet-400/20 bg-theme-surface p-7 ${isInvoice ? "max-w-xl" : "max-w-sm"}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-5 flex items-center justify-between">
          <h3 className="text-lg font-semibold text-theme-1">{title}</h3>
          <button onClick={attemptClose} className="text-theme-4 hover:text-theme-1">
            ✕
          </button>
        </div>
        {canUseInvoice && (
          <div className="mb-4 flex gap-2">
            {(["simples", "fatura"] as const).map((m) => (
              <button
                key={m}
                type="button"
                onClick={() => switchMode(m)}
                className={`flex-1 rounded-xl border py-2.5 text-sm font-semibold transition-colors ${
                  mode === m
                    ? "border-transparent bg-gradient-to-br from-violet-700 to-violet-400 text-theme-bg"
                    : "border-theme-border bg-theme-bg text-theme-3 hover:border-violet-400/50"
                }`}
              >
                {m === "simples" ? "Saída simples" : "Fatura"}
              </button>
            ))}
          </div>
        )}
        {canUseInvoice && invoiceOpened && (
          <div className={isInvoice ? "" : "hidden"}>
            <InvoiceCreatePanel
              profileId={profileId}
              defaultDate={defaultDate}
              availableTags={availableTags}
              onCreateTag={onCreateTag}
              onDirtyChange={setInvoiceDirty}
              onRegistered={async () => {
                await onInvoiceSaved();
                onClose();
              }}
            />
          </div>
        )}
        <form onSubmit={handleSubmit} className={`flex flex-col gap-4 ${isInvoice ? "hidden" : ""}`}>
          {editing && (
            <div className="flex flex-col gap-1.5">
              <span className="font-mono text-xs uppercase tracking-wide text-theme-3">Tipo</span>
              <div className="flex gap-2" title={lockReason ?? undefined}>
                {(["in", "out"] as const).map((k) => (
                  <button
                    key={k}
                    type="button"
                    disabled={!!lockReason}
                    onClick={() => setEditKind(k)}
                    className={`flex-1 rounded-xl border py-2.5 text-sm font-semibold transition-colors disabled:cursor-not-allowed ${
                      editKind === k
                        ? k === "out"
                          ? "border-transparent bg-gradient-to-br from-rose-600 to-rose-400 text-theme-bg"
                          : "border-transparent bg-gradient-to-br from-violet-700 to-violet-400 text-theme-bg"
                        : "border-theme-border bg-theme-bg text-theme-3 hover:border-violet-400/50 disabled:opacity-50 disabled:hover:border-theme-border"
                    }`}
                  >
                    {k === "in" ? "Entrada" : "Saída"}
                  </button>
                ))}
              </div>
              {lockReason && <span className="text-[11px] text-theme-4">{lockReason}</span>}
            </div>
          )}
          <label className="flex flex-col gap-1.5">
            <span className="font-mono text-xs uppercase tracking-wide text-theme-3">Nome</span>
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Ex: Consultoria — Cliente A"
              className="rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 text-sm text-theme-1 outline-none focus:border-violet-400"
            />
          </label>
          <label className="flex flex-col gap-1.5">
            <span className="font-mono text-xs uppercase tracking-wide text-theme-3">Data {isEditingInstallment ? "(desta parcela)" : ""}</span>
            <input
              type="date"
              value={date}
              onChange={(e) => setDate(e.target.value)}
              className="rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 text-sm text-theme-1 outline-none focus:border-violet-400"
            />
          </label>
          <label className="flex flex-col gap-1.5">
            <span className="font-mono text-xs uppercase tracking-wide text-theme-3">
              Valor (R$) {isEditingInstallment ? "(desta parcela)" : ""}
            </span>
            <MoneyInput value={amount} onChange={setAmount} />
          </label>

          <div className="flex flex-col gap-1.5">
            <span className="font-mono text-xs uppercase tracking-wide text-theme-3">Tags</span>
            <TagAssignPicker tags={availableTags} selected={tagIds} onToggle={toggleTag} onCreate={onCreateTag} />
          </div>

          {isEditingInstallment && (
            <label className="flex items-center gap-2 text-xs text-theme-3">
              <input
                type="checkbox"
                checked={renameWholeGroup}
                onChange={(e) => setRenameWholeGroup(e.target.checked)}
                className="h-3.5 w-3.5 accent-violet-500"
              />
              Aplicar este nome a todas as {editing?.installmentCount} parcelas desta compra
            </label>
          )}
          {isEditingInstallment && onViewGroup && editing && (
            <button
              type="button"
              onClick={() => onViewGroup(editing)}
              className="self-start text-xs text-theme-4 underline decoration-dotted hover:text-violet-300"
            >
              Ver todas as {editing.installmentCount} parcelas
            </button>
          )}

          {isExpense && !editing && (
            <>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setPayType("avista")}
                  className={`flex-1 rounded-xl border py-2.5 text-sm font-semibold transition-colors ${
                    payType === "avista"
                      ? "border-transparent bg-gradient-to-br from-violet-700 to-violet-400 text-theme-bg"
                      : "border-theme-border bg-theme-bg text-theme-3 hover:border-violet-400/50"
                  }`}
                >
                  À vista
                </button>
                <button
                  type="button"
                  onClick={() => setPayType("parcelado")}
                  className={`flex-1 rounded-xl border py-2.5 text-sm font-semibold transition-colors ${
                    payType === "parcelado"
                      ? "border-transparent bg-gradient-to-br from-violet-700 to-violet-400 text-theme-bg"
                      : "border-theme-border bg-theme-bg text-theme-3 hover:border-violet-400/50"
                  }`}
                >
                  Parcelado
                </button>
              </div>
              {payType === "parcelado" && (
                <>
                  <label className="flex flex-col gap-1.5">
                    <span className="font-mono text-xs uppercase tracking-wide text-theme-3">Número de parcelas</span>
                    <input
                      type="number"
                      min="2"
                      step="1"
                      value={installments}
                      onChange={(e) => setInstallments(e.target.value)}
                      placeholder="Ex: 12"
                      className="rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 text-sm text-theme-1 outline-none focus:border-violet-400"
                    />
                  </label>
                  <div className="rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 font-mono text-xs text-theme-3">
                    Valor de cada parcela: <strong className="text-violet-300">{fmt(perInstallment)}</strong>
                    <div className="mt-1 text-theme-4">Gera {installmentCountValue || 0} lançamentos, um por mês.</div>
                  </div>
                </>
              )}
            </>
          )}

          {error && <div className="text-sm text-rose-400">{error}</div>}
          <div className="mt-1.5 flex gap-2">
            {editing && onDelete && (
              <button
                type="button"
                onClick={() => onDelete(editing)}
                disabled={saving}
                className="rounded-xl border border-rose-400/35 px-4 py-3 text-sm font-semibold text-rose-400 transition-colors hover:bg-rose-500/10 disabled:opacity-60"
              >
                Excluir
              </button>
            )}
            <button
              type="submit"
              disabled={saving}
              className={`flex-1 rounded-xl py-3 text-sm font-bold text-theme-bg transition hover:brightness-110 disabled:opacity-60 disabled:hover:brightness-100 ${
                isExpense ? "bg-gradient-to-br from-rose-600 to-rose-400" : "bg-gradient-to-br from-violet-700 to-violet-400"
              }`}
            >
              {editing ? "Salvar alterações" : isExpense ? "Registrar saída" : "Registrar entrada"}
            </button>
          </div>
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
      <ConfirmModal
        open={confirmingDropInvoice}
        title="Descartar a fatura digitada?"
        message="A fatura preenchida no modo Fatura não foi registrada nem salva como rascunho e será perdida ao registrar esta saída simples."
        confirmLabel="Registrar e descartar fatura"
        cancelLabel="Voltar"
        danger
        onConfirm={() => {
          setConfirmingDropInvoice(false);
          void save();
        }}
        onCancel={() => setConfirmingDropInvoice(false)}
      />
    </div>
  );
}
