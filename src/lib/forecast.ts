import { MonthlyAverage } from "./api";
import { centsSign, fmtMonthYear } from "./format";

/**
 * Previsão de quando um valor fica coberto: mês corrente (real) +
 * ceil(necessário / lucro médio) meses, com o lucro médio dos últimos 12 meses
 * fechados (`MonthlyAverage`). `needed` é o `missing` de um item (`Target.missing`,
 * previsão independente — cada item contra o saldo inteiro) ou o da linha "Todos os
 * objetivos juntos" (`TargetsOverview.missing`). `reachedLabel` quando nada falta;
 * "sem previsão" sem dados ou com lucro médio ≤ 0.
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
