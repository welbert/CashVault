import { Invoice, InvoiceInput, InvoiceSuggestion } from "./api";

/** Item da fatura enquanto está sendo editado no formulário. */
export type InvoiceFormItem = {
  /** Chave estável só pro React (não vai pro banco). */
  key: string;
  name: string;
  amount: number;
  tagIds: number[];
  /** Rótulo "k/n" digitado; vazio = sem parcela. */
  parcela: string;
  isFixed: boolean;
  /** Veio da sugestão automática (fatura anterior) — só pra destacar na tela. */
  suggested: boolean;
};

export type InvoiceFormState = {
  name: string;
  date: string;
  total: number;
  items: InvoiceFormItem[];
};

/** Formato do JSON salvo em invoice_drafts.payload. */
export type InvoiceDraftPayload = {
  version: 1;
  name: string;
  date: string;
  total: number;
  items: Omit<InvoiceFormItem, "key">[];
};

let keySeq = 0;
export function newItemKey(): string {
  keySeq += 1;
  return `item-${Date.now()}-${keySeq}`;
}

export function emptyItem(partial: Partial<InvoiceFormItem> = {}): InvoiceFormItem {
  return { key: newItemKey(), name: "", amount: 0, tagIds: [], parcela: "", isFixed: false, suggested: false, ...partial };
}

/** Valores de dinheiro sempre comparados em centavos inteiros — evita erro de ponto flutuante (0,1 + 0,2). */
export function toCents(value: number): number {
  return Math.round(value * 100);
}

export type ParsedParcela = { index: number; count: number } | null | "invalid";

/** Maior n aceito em "k/n" — mesmo limite do backend (MAX_INSTALLMENT_COUNT em commands/invoices.rs). */
export const MAX_PARCELA_COUNT = 999;

/** "" → null (sem parcela); "2/10" → {2,10}; qualquer outra coisa, ou fora de 1 ≤ k ≤ n ≤ 999 → "invalid". */
export function parseParcela(raw: string): ParsedParcela {
  const s = raw.trim();
  if (!s) return null;
  // até 3 dígitos cada (com zeros à esquerda tolerados): número enorme nunca vira float impreciso
  const m = /^0*(\d{1,3})\s*\/\s*0*(\d{1,3})$/.exec(s);
  if (!m) return "invalid";
  const index = Number(m[1]);
  const count = Number(m[2]);
  if (index < 1 || index > count || count > MAX_PARCELA_COUNT) return "invalid";
  return { index, count };
}

export function formatParcela(index: number | null, count: number | null): string {
  return index != null && count != null ? `${index}/${count}` : "";
}

export type ItemProblem = "name" | "amount" | "parcela";

export function itemProblems(item: InvoiceFormItem): ItemProblem[] {
  const problems: ItemProblem[] = [];
  if (!item.name.trim()) problems.push("name");
  if (toCents(item.amount) <= 0) problems.push("amount");
  if (parseParcela(item.parcela) === "invalid") problems.push("parcela");
  return problems;
}

export type InvoiceCheck = {
  totalCents: number;
  sumCents: number;
  /** total − soma: > 0 falta distribuir, < 0 passou do total. */
  diffCents: number;
  status: "no-total" | "missing" | "over" | "ok";
  itemsValid: boolean;
  canSubmit: boolean;
};

/** Mesma regra que o backend revalida em commands/invoices.rs (validate_invoice). */
export function checkInvoice(state: InvoiceFormState): InvoiceCheck {
  const totalCents = toCents(state.total);
  const sumCents = state.items.reduce((acc, it) => acc + toCents(it.amount), 0);
  const diffCents = totalCents - sumCents;
  const status = totalCents <= 0 ? "no-total" : diffCents > 0 ? "missing" : diffCents < 0 ? "over" : "ok";
  const itemsValid = state.items.length > 0 && state.items.every((it) => itemProblems(it).length === 0);
  const canSubmit = status === "ok" && itemsValid && !!state.name.trim() && !!state.date;
  return { totalCents, sumCents, diffCents, status, itemsValid, canSubmit };
}

export function toInvoiceInput(state: InvoiceFormState): InvoiceInput {
  return {
    name: state.name.trim(),
    date: state.date,
    total: toCents(state.total) / 100,
    items: state.items.map((it) => {
      const parcela = parseParcela(it.parcela);
      const p = parcela && parcela !== "invalid" ? parcela : null;
      return {
        name: it.name.trim(),
        amount: toCents(it.amount) / 100,
        tagIds: it.tagIds,
        installmentIndex: p?.index ?? null,
        installmentCount: p?.count ?? null,
        isFixed: it.isFixed,
      };
    }),
  };
}

export function stateFromInvoice(invoice: Invoice): InvoiceFormState {
  return {
    name: invoice.name,
    date: invoice.date,
    total: invoice.total,
    items: invoice.items.map((it) =>
      emptyItem({
        name: it.name,
        amount: it.amount,
        tagIds: it.tags.map((t) => t.id),
        parcela: formatParcela(it.installmentIndex, it.installmentCount),
        isFixed: it.isFixed,
      }),
    ),
  };
}

/**
 * Fatura nova pré-preenchida com a sugestão do backend (itens que continuam da
 * fatura anterior — regra em next_invoice_items, commands/invoices.rs). O nome
 * também vem da fatura anterior (normalmente é o mesmo cartão, "Fatura Nubank");
 * o total começa vazio — o usuário digita o valor da fatura nova.
 */
export function stateFromSuggestion(suggestion: InvoiceSuggestion | null, defaultDate: string): InvoiceFormState {
  return {
    name: suggestion?.sourceName ?? "",
    date: defaultDate,
    total: 0,
    items: (suggestion?.items ?? []).map((it) =>
      emptyItem({
        name: it.name,
        amount: it.amount,
        tagIds: it.tags.map((t) => t.id),
        parcela: formatParcela(it.installmentIndex, it.installmentCount),
        isFixed: it.isFixed,
        suggested: true,
      }),
    ),
  };
}

export function draftPayload(state: InvoiceFormState): string {
  const payload: InvoiceDraftPayload = {
    version: 1,
    name: state.name,
    date: state.date,
    total: state.total,
    items: state.items.map(({ key: _key, ...rest }) => rest),
  };
  return JSON.stringify(payload);
}

/**
 * Lê o rascunho salvo; null se o JSON estiver inválido. Tags excluídas depois do
 * rascunho não são filtradas aqui: o seletor só mostra tags existentes e o backend
 * ignora ids que não são tags do perfil ao gravar.
 */
export function stateFromDraft(payload: string): InvoiceFormState | null {
  try {
    const parsed = JSON.parse(payload) as Partial<InvoiceDraftPayload>;
    return {
      name: typeof parsed.name === "string" ? parsed.name : "",
      date: typeof parsed.date === "string" ? parsed.date : "",
      total: typeof parsed.total === "number" ? parsed.total : 0,
      items: (Array.isArray(parsed.items) ? parsed.items : []).map((it) =>
        emptyItem({
          name: String(it?.name ?? ""),
          amount: typeof it?.amount === "number" ? it.amount : 0,
          tagIds: Array.isArray(it?.tagIds) ? it.tagIds.filter((id) => typeof id === "number") : [],
          parcela: String(it?.parcela ?? ""),
          isFixed: !!it?.isFixed,
          suggested: !!it?.suggested,
        }),
      ),
    };
  } catch {
    return null;
  }
}

/** Compara dois estados ignorando as chaves React (pra saber se há alteração não salva). */
export function sameInvoiceState(a: InvoiceFormState, b: InvoiceFormState): boolean {
  const strip = (s: InvoiceFormState) => JSON.stringify({ ...s, items: s.items.map(({ key: _key, ...rest }) => rest) });
  return strip(a) === strip(b);
}
