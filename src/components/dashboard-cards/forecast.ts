import { MonthlyAverage } from "../../lib/api";
import { centsSign, fmtMonthYear } from "../../lib/format";

/**
 * Previsão de quando a meta/compra é atingida: mês corrente (real) +
 * ceil(faltante / lucro médio) meses, com o lucro médio dos últimos 12 meses
 * fechados (`DashboardData.monthlyAverage`). `reachedLabel` quando nada falta;
 * "sem previsão" sem dados ou com lucro médio ≤ 0.
 */
export function forecastLabel(missing: number, avg: MonthlyAverage, reachedLabel: string): string {
  // comparações em centavos: resíduo de float não conta como "falta" nem como lucro
  if (centsSign(missing) <= 0) return reachedLabel;
  if (avg.monthsCount === 0 || centsSign(avg.avgLucro) <= 0) return "sem previsão";
  const months = Math.ceil(missing / avg.avgLucro);
  // lucro médio irrisório daria uma data absurda (ou inválida pro Date).
  if (months > 1200) return "mais de 100 anos";
  const now = new Date();
  return fmtMonthYear(now.getFullYear(), now.getMonth() + 1 + months);
}
