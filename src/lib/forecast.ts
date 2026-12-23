import { MonthlyAverage } from "./api";
import { centsSign, fmtMonthYear } from "./format";

/**
 * Previsão de quando a meta/compra fica coberta: mês corrente (real) +
 * ceil(necessário / lucro médio) meses, com o lucro médio dos últimos 12 meses
 * fechados (`MonthlyAverage`). `needed` é o `Target.cumulativeNeeded` — a soma do
 * que falta para este item **e todos os da frente na fila de prioridade** (regra
 * sequencial: o lucro futuro cobre a fila em ordem). `reachedLabel` quando nada
 * falta; "sem previsão" sem dados ou com lucro médio ≤ 0.
 */
export function forecastLabel(needed: number, avg: MonthlyAverage, reachedLabel: string): string {
  // comparações em centavos: resíduo de float não conta como "falta" nem como lucro
  if (centsSign(needed) <= 0) return reachedLabel;
  if (avg.monthsCount === 0 || centsSign(avg.avgLucro) <= 0) return "sem previsão";
  const months = Math.ceil(needed / avg.avgLucro);
  // lucro médio irrisório daria uma data absurda (ou inválida pro Date).
  if (months > 1200) return "mais de 100 anos";
  const now = new Date();
  return fmtMonthYear(now.getFullYear(), now.getMonth() + 1 + months);
}
