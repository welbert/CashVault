import { TagWithUsage } from "../lib/api";
import { fmt } from "../lib/format";
import { checkInvoice, emptyItem, InvoiceFormItem, InvoiceFormState, itemProblems } from "../lib/invoice";
import { MoneyInput } from "./MoneyInput";
import { TagAssignPicker } from "./TagAssignPicker";

type Props = {
  state: InvoiceFormState;
  onChange: (next: InvoiceFormState) => void;
  availableTags: TagWithUsage[];
  onCreateTag: (name: string) => Promise<TagWithUsage>;
};

const inputClass =
  "rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 text-sm text-theme-1 outline-none focus:border-violet-400";
const labelClass = "font-mono text-xs uppercase tracking-wide text-theme-3";

const STATUS_STYLE = {
  "no-total": { text: "text-theme-3", bar: "bg-theme-4" },
  missing: { text: "text-amber-400", bar: "bg-amber-400" },
  over: { text: "text-rose-400", bar: "bg-rose-400" },
  ok: { text: "text-emerald-400", bar: "bg-emerald-400" },
} as const;

/**
 * Campos de uma fatura de cartão (cabeçalho + itens + conferência do total).
 * Controlado: o estado vive no pai (criação dentro do TransactionModal, edição
 * no InvoiceModal) — os dois usam a mesma validação de src/lib/invoice.ts.
 */
export function InvoiceFields({ state, onChange, availableTags, onCreateTag }: Props) {
  const check = checkInvoice(state);
  const style = STATUS_STYLE[check.status];
  const incompleteCount = state.items.filter((it) => itemProblems(it).some((p) => p !== "parcela")).length;
  const badParcelaCount = state.items.filter((it) => itemProblems(it).includes("parcela")).length;

  function patch(partial: Partial<InvoiceFormState>) {
    onChange({ ...state, ...partial });
  }

  function patchItem(key: string, partial: Partial<InvoiceFormItem>) {
    patch({ items: state.items.map((it) => (it.key === key ? { ...it, ...partial } : it)) });
  }

  function toggleItemTag(key: string, tagId: number) {
    const item = state.items.find((it) => it.key === key);
    if (!item) return;
    const tagIds = item.tagIds.includes(tagId) ? item.tagIds.filter((id) => id !== tagId) : [...item.tagIds, tagId];
    patchItem(key, { tagIds });
  }

  function addRemainder() {
    if (check.diffCents <= 0) return;
    patch({ items: [...state.items, emptyItem({ name: "Outros", amount: check.diffCents / 100 })] });
  }

  const message =
    check.status === "no-total"
      ? "Informe o valor total da fatura"
      : check.status === "missing"
        ? `O total ainda não foi alcançado: faltam ${fmt(check.diffCents / 100)}`
        : check.status === "over"
          ? `Os itens passam do total em ${fmt(-check.diffCents / 100)}`
          : "Total conferido ✓";
  const fillPct = check.totalCents > 0 ? Math.min((check.sumCents / check.totalCents) * 100, 100) : 0;

  return (
    <div className="flex flex-col gap-4">
      <label className="flex flex-col gap-1.5">
        <span className={labelClass}>Nome</span>
        <input value={state.name} onChange={(e) => patch({ name: e.target.value })} placeholder="Ex: Fatura Nubank" className={inputClass} />
      </label>
      <div className="flex gap-3">
        <label className="flex flex-1 flex-col gap-1.5">
          <span className={labelClass}>Data do pagamento</span>
          <input type="date" value={state.date} onChange={(e) => patch({ date: e.target.value })} className={inputClass} />
        </label>
        <label className="flex flex-1 flex-col gap-1.5">
          <span className={labelClass}>Valor total (R$)</span>
          <MoneyInput value={state.total} onChange={(total) => patch({ total })} />
        </label>
      </div>

      <div className="flex flex-col gap-2">
        <span className={labelClass}>Itens da fatura</span>
        {state.items.length === 0 && (
          <div className="rounded-xl border border-dashed border-theme-border px-3.5 py-3 text-center text-xs text-theme-4">Nenhum item ainda.</div>
        )}
        {state.items.map((it) => {
          const problems = itemProblems(it);
          return (
            <div
              key={it.key}
              className={`flex flex-col gap-2 rounded-xl border bg-theme-bg/40 p-3 ${it.suggested ? "border-violet-400/40" : "border-theme-border"}`}
            >
              {it.suggested && (
                <span className="self-start rounded-full bg-violet-500/15 px-2 py-0.5 font-mono text-[10px] uppercase tracking-wide text-violet-300">
                  sugerido da fatura anterior
                </span>
              )}
              <div className="flex items-center gap-2">
                <input
                  value={it.name}
                  onChange={(e) => patchItem(it.key, { name: e.target.value })}
                  placeholder="Descrição"
                  aria-label="Descrição do item"
                  className={`min-w-0 flex-1 ${inputClass}`}
                />
                <div className="flex w-36 flex-col" aria-label="Valor do item">
                  <MoneyInput value={it.amount} onChange={(amount) => patchItem(it.key, { amount })} />
                </div>
                <button
                  type="button"
                  onClick={() => patch({ items: state.items.filter((x) => x.key !== it.key) })}
                  className="w-6 shrink-0 text-theme-4 hover:text-rose-400"
                  title="Remover item"
                  aria-label="Remover item"
                >
                  ✕
                </button>
              </div>
              <div className="flex items-start gap-2">
                <div className="min-w-0 flex-1">
                  <TagAssignPicker
                    tags={availableTags}
                    selected={it.tagIds}
                    onToggle={(tagId) => toggleItemTag(it.key, tagId)}
                    onCreate={onCreateTag}
                    limit={0}
                  />
                </div>
                <input
                  value={it.parcela}
                  onChange={(e) => patchItem(it.key, { parcela: e.target.value })}
                  placeholder="k/n"
                  title="Parcela (opcional), ex: 2/10"
                  aria-label="Parcela"
                  className={`w-16 rounded-lg border bg-theme-bg px-2 py-1 text-center font-mono text-xs text-theme-1 outline-none focus:border-violet-400 ${
                    problems.includes("parcela") ? "border-rose-400" : "border-theme-border"
                  }`}
                />
                <label className="flex cursor-pointer items-center gap-1.5 py-1 text-xs text-theme-3 hover:text-theme-1" title="Gasto fixo (se repete todo mês)">
                  <input
                    type="checkbox"
                    checked={it.isFixed}
                    onChange={(e) => patchItem(it.key, { isFixed: e.target.checked })}
                    className="h-3.5 w-3.5 accent-violet-500"
                  />
                  Fixo
                </label>
              </div>
            </div>
          );
        })}
        <button
          type="button"
          onClick={() => patch({ items: [...state.items, emptyItem()] })}
          className="rounded-xl border border-dashed border-theme-border py-2.5 text-sm text-theme-3 hover:border-violet-400/50 hover:text-violet-300"
        >
          + Adicionar item
        </button>
      </div>

      <div className="flex flex-col gap-1.5 rounded-xl border border-theme-border bg-theme-bg px-3.5 py-3 text-sm">
        <div className="font-mono text-xs text-theme-3">
          Distribuído: <strong className="text-theme-1">{fmt(check.sumCents / 100)}</strong> de{" "}
          <strong className="text-theme-1">{fmt(check.totalCents / 100)}</strong>
        </div>
        <div className="h-1.5 overflow-hidden rounded-full bg-theme-hover">
          <div className={`h-full rounded-full transition-all ${style.bar}`} style={{ width: `${fillPct}%` }} />
        </div>
        <div role="status" className={`text-xs ${style.text}`}>
          {message}
        </div>
        {incompleteCount > 0 && (
          <div className="text-xs text-rose-400">
            {incompleteCount} item{incompleteCount === 1 ? "" : "s"} sem descrição ou com valor zerado.
          </div>
        )}
        {badParcelaCount > 0 && <div className="text-xs text-rose-400">Parcela inválida: use k/n com 1 ≤ k ≤ n ≤ 999 (ex: 2/10).</div>}
        {check.status === "missing" && (
          <button
            type="button"
            onClick={addRemainder}
            className="mt-1 rounded-lg border border-theme-border bg-theme-surface py-2 text-xs font-semibold text-theme-2 hover:border-violet-400 hover:text-violet-300"
          >
            Lançar {fmt(check.diffCents / 100)} em "Outros"
          </button>
        )}
      </div>
    </div>
  );
}
