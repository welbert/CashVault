import { centsSign, fmt } from "../../lib/format";
import { DashboardCardProps } from "./catalog";

/** Quantos meses o saldo cobre no gasto médio — "—" sem gasto médio, 0 com saldo ≤ 0. */
function coverageLabel(saldo: number, avgOut: number): string {
  if (centsSign(avgOut) <= 0) return "—";
  const months = centsSign(saldo) <= 0 ? 0 : Math.floor(saldo / avgOut);
  return `~${months} ${months === 1 ? "mês" : "meses"}`;
}

export function MediaMensalCard({ data }: DashboardCardProps) {
  const avg = data.monthlyAverage;
  return (
    <div className="flex h-full flex-col overflow-y-auto rounded-2xl border border-theme-border bg-theme-surface p-5">
      <div className="mb-2 font-mono text-xs uppercase tracking-wide text-theme-3">Média mensal</div>
      {avg.monthsCount === 0 ? (
        <div className="text-xs text-theme-4">Nenhum mês fechado com lançamentos nos últimos 12 meses.</div>
      ) : (
        <>
          <div className="flex flex-wrap items-center justify-between gap-x-2 border-b border-theme-border py-1.5">
            <span className="text-sm text-rose-400">gasto médio</span>
            <span className="font-mono text-base font-semibold text-rose-400">{fmt(avg.avgOut)}</span>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-x-2 border-b border-theme-border py-1.5">
            <span className="text-sm text-violet-300">lucro médio</span>
            <span className={`font-mono text-base font-semibold ${centsSign(avg.avgLucro) < 0 ? "text-rose-400" : "text-violet-300"}`}>
              {fmt(avg.avgLucro)}
            </span>
          </div>
          <div
            className="flex flex-wrap items-center justify-between gap-x-2 py-1.5 text-xs text-theme-3"
            title="Saldo em caixa dividido pelo gasto médio."
          >
            <span>o caixa cobre</span>
            <strong className="text-theme-1">{coverageLabel(avg.currentSaldo, avg.avgOut)}</strong>
          </div>
          <div className="mt-auto pt-1 font-mono text-[10px] text-theme-4">
            base: {avg.monthsCount} {avg.monthsCount === 1 ? "mês" : "meses"}
          </div>
        </>
      )}
    </div>
  );
}
