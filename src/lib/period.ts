import { Transaction } from "./api";
import { MONTH_NAMES } from "../strings";
import { localIsoDate } from "./format";

/**
 * Período da tela Movimentações. Todos viram um intervalo [start, end] de datas ISO
 * (extremos inclusos) — o mesmo vai pra `list_transactions` e pro CSV exportado.
 *
 * - `current`: mês corrente inteiro (dia 01 ao último dia), incluindo lançamentos
 *   futuros do mês, que aparecem como "previsto".
 * - `rolling`: últimos N dias terminando HOJE (hoje − (N−1) até hoje) — sem futuros.
 * - `month`: mês escolhido (ou o ano todo, `month: null`), incluindo futuros/previstos.
 */
export type Period =
  | { mode: "current" }
  | { mode: "rolling"; days: RollingDays }
  | { mode: "month"; year: number; month: number | null };

export const ROLLING_DAYS = [30, 60, 180, 360] as const;
export type RollingDays = (typeof ROLLING_DAYS)[number];

const pad = (n: number) => String(n).padStart(2, "0");

function lastDay(year: number, month: number): number {
  return new Date(year, month, 0).getDate();
}

export function periodRange(p: Period, today: Date = new Date()): { start: string; end: string } {
  const y = today.getFullYear();
  const m = today.getMonth() + 1;
  switch (p.mode) {
    case "current":
      return { start: `${y}-${pad(m)}-01`, end: `${y}-${pad(m)}-${pad(lastDay(y, m))}` };
    case "rolling": {
      const start = new Date(y, today.getMonth(), today.getDate() - (p.days - 1));
      return { start: localIsoDate(start), end: localIsoDate(today) };
    }
    case "month":
      if (p.month == null) return { start: `${p.year}-01-01`, end: `${p.year}-12-31` };
      return { start: `${p.year}-${pad(p.month)}-01`, end: `${p.year}-${pad(p.month)}-${pad(lastDay(p.year, p.month))}` };
  }
}

/** "Dez · 01 a 22" — rótulo do atalho "Mês atual". */
export function currentMonthLabel(today: Date = new Date()): string {
  return `${MONTH_NAMES[today.getMonth()]} · 01 a ${pad(today.getDate())}`;
}

/** Sufixo do nome do arquivo CSV exportado. */
export function periodFileSuffix(p: Period, today: Date = new Date()): string {
  switch (p.mode) {
    case "current":
      return `${today.getFullYear()}-${pad(today.getMonth() + 1)}`;
    case "rolling":
      return `ultimos-${p.days}-dias-${localIsoDate(today)}`;
    case "month":
      return p.month == null ? `${p.year}` : `${p.year}-${pad(p.month)}`;
  }
}

/**
 * Por que o tipo (entrada ↔ saída) não pode ser trocado na edição — mesma regra do
 * backend (`type_switch_block_reason` em commands/transactions.rs); null = pode.
 */
export function typeLockReason(t: Transaction): string | null {
  if (t.installmentGroupId != null) return "Lançamento parcelado — o tipo não pode ser trocado.";
  if (t.invoiceId != null) return "Item de fatura — o tipo não pode ser trocado.";
  if (t.billId != null) return "Pagamento de conta fixa — o tipo não pode ser trocado.";
  if (t.isYieldLaunch) return "Lançamento de rendimento do caixa — o tipo não pode ser trocado.";
  if (t.hasYieldTag) return "Lançamento com a tag do rendimento do caixa — o tipo não pode ser trocado (viraria um segundo rendimento do mês).";
  return null;
}
