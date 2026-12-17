import { centsSign, fmt, fmtShort } from "../../lib/format";
import { MONTH_NAMES } from "../../strings";
import { DashboardCardProps } from "./catalog";

/**
 * Card "Resultado mensal" (CardKey `variacao_mensal`, mantida por compatibilidade
 * com os layouts já salvos): lucro de cada mês do ano com um ponto colorido —
 * verde (> 0), vermelho (< 0), destaque (= 0). Meses depois do selecionado
 * ficam com "···" (ainda sem dados, diferente de "zero").
 */
export function VariacaoMensalCard({ data, month }: DashboardCardProps) {
  return (
    <div className="h-full overflow-y-auto rounded-2xl border border-theme-border bg-theme-surface p-5">
      <div className="mb-2 font-mono text-xs uppercase tracking-wide text-theme-3">Resultado mensal</div>
      <div className="mt-1 flex flex-wrap gap-1">
        {MONTH_NAMES.map((name, i) => {
          const m = i + 1;
          if (m > month) {
            return (
              <div key={m} className="min-w-[44px] flex-1 rounded-lg bg-theme-hover/40 py-1.5 text-center opacity-30">
                <div className="font-mono text-[10px] uppercase text-theme-4">{name}</div>
                <div className="font-mono text-[10px] text-theme-4">···</div>
              </div>
            );
          }
          const summary = m === month ? data.monthTotals : data.monthHistory.find((h) => h.month === m);
          const lucro = summary?.lucro ?? 0;
          // decidido em centavos: resíduo de float (ex.: 5e-17) é "= 0", não positivo/negativo
          const sign = centsSign(lucro);
          const dot = sign > 0 ? "bg-emerald-400" : sign < 0 ? "bg-rose-400" : "bg-violet-400";
          return (
            <div
              key={m}
              title={`${name}: ${fmt(lucro)}`}
              className={`min-w-[44px] flex-1 overflow-hidden rounded-lg py-1.5 text-center ${
                m === month ? "border border-violet-400/50 bg-violet-400/10" : "bg-theme-hover/40"
              }`}
            >
              <div className="flex items-center justify-center gap-1 font-mono text-[10px] uppercase text-theme-4">
                {name}
                <i className={`h-1.5 w-1.5 shrink-0 rounded-full ${dot}`} />
              </div>
              <div className="whitespace-nowrap font-mono text-[10px] font-semibold text-theme-1">{fmtShort(lucro)}</div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
