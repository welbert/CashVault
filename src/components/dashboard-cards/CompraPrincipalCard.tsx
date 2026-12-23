import { GoalDonut } from "../charts/GoalDonut";
import { fmt } from "../../lib/format";
import { DashboardCardProps } from "./catalog";
import { forecastLabel } from "../../lib/forecast";

export function CompraPrincipalCard({ data, primaryPurchase, allPurchasesCompleted, missingForPurchase }: DashboardCardProps) {
  return (
    <div className="h-full overflow-y-auto rounded-2xl border border-theme-border bg-theme-surface p-5 text-center">
      <div className="mb-2 font-mono text-xs uppercase tracking-wide text-theme-3">Compra principal</div>
      {primaryPurchase ? (
        <>
          <GoalDonut pct={primaryPurchase.pct} />
          <div className="mt-3 text-xs text-theme-3">
            faltam para a compra
            <strong className="mt-1 block text-xl font-semibold text-amber-600">{fmt(missingForPurchase)}</strong>
          </div>
          <div className="mt-4 flex justify-between border-t border-theme-border pt-3 text-xs text-theme-3">
            <span>{primaryPurchase.name}</span>
            <strong className="text-theme-1">
              {fmt(primaryPurchase.allocated)} de {fmt(primaryPurchase.targetValue)}
            </strong>
          </div>
          <div
            className="flex justify-between pt-2 text-xs text-theme-3"
            title="Mês atual + o que falta para este item e para os que estão na frente da fila de prioridades, dividido pelo lucro médio dos últimos 12 meses fechados (ver card Média mensal)."
          >
            <span>Previsão</span>
            <strong className="text-theme-1">{forecastLabel(primaryPurchase.cumulativeNeeded, data.monthlyAverage, "compra atingida")}</strong>
          </div>
        </>
      ) : allPurchasesCompleted ? (
        <div className="py-6 text-sm text-theme-4">Todas as compras foram concluídas.</div>
      ) : (
        <div className="py-6 text-sm text-theme-4">Nenhuma compra futura cadastrada ainda — crie uma em Metas &amp; Compras.</div>
      )}
    </div>
  );
}
