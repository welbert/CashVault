import { ReactNode } from "react";
import { MonthlyAverage, Target } from "../lib/api";
import { forecastLabel } from "../lib/forecast";
import { centsSign, fmt } from "../lib/format";
import { effectivePrimary, isCompleted, targetIcon } from "../lib/targets";

type Props = {
  /** Itens de um tipo só, na ordem de `api.targets.list` (fila, concluídas no fim). */
  targets: Target[];
  /** Posição (1-based) de cada item ativo na fila única de metas + compras. */
  rankOf: Map<number, number>;
  /** null enquanto carrega — a linha de previsão fica oculta. */
  avg: MonthlyAverage | null;
  onEdit: (target: Target) => void;
  onDelete: (target: Target) => void;
  onSetPrimary: (id: number) => void;
  onToggleCompleted: (target: Target) => void;
  emptyLabel: string;
};

function Badge({ className, children }: { className: string; children: ReactNode }) {
  return <span className={`whitespace-nowrap rounded-lg px-2.5 py-1 text-xs font-bold ${className}`}>{children}</span>;
}

/**
 * Etiquetas do card: "✓ Comprado" (concluída), "− falta" (ainda não coberta), "🏆 Meta batida"
 * ou "✓ Valor reservado" (coberta), e "+ sobra" só no último item da fila, quando o saldo
 * cobre a fila inteira e ainda sobra.
 */
function StatusBadges({ t }: { t: Target }) {
  if (isCompleted(t)) return <Badge className="bg-theme-hover text-violet-300">✓ Comprado</Badge>;
  if (centsSign(t.missing) > 0) return <Badge className="bg-rose-500/15 text-rose-400">− {fmt(t.missing)}</Badge>;
  const hasSurplus = centsSign(t.surplus) > 0;
  return (
    <span className="flex flex-wrap gap-1.5">
      {t.kind === "goal" && <Badge className="bg-amber-500/15 text-amber-400">🏆 Meta batida</Badge>}
      {t.kind === "purchase" && !hasSurplus && <Badge className="bg-emerald-500/15 text-emerald-400">✓ Valor reservado</Badge>}
      {hasSurplus && (
        <span title="O que sobra do saldo depois de cobrir todas as metas e compras da fila">
          <Badge className="bg-emerald-500/15 text-emerald-400">+ {fmt(t.surplus)}</Badge>
        </span>
      )}
    </span>
  );
}

export function TargetList({ targets, rankOf, avg, onEdit, onDelete, onSetPrimary, onToggleCompleted, emptyLabel }: Props) {
  if (targets.length === 0) {
    return <div className="px-5 py-7 text-center text-sm text-theme-4">{emptyLabel}</div>;
  }

  // Sem nenhuma marcada, o Dashboard usa a primeira ativa da fila — reflete isso aqui.
  const primaryId = effectivePrimary(targets)?.id ?? null;

  return (
    <div className="flex flex-col divide-y divide-theme-border">
      {targets.map((t) => {
        const completed = isCompleted(t);
        const reachedGoal = t.kind === "goal" && centsSign(t.missing) <= 0;
        const isPrimary = t.id === primaryId;
        const rank = rankOf.get(t.id);
        const bar = reachedGoal
          ? "from-amber-600 to-amber-400"
          : t.kind === "purchase"
            ? "from-emerald-600 to-emerald-400"
            : "from-violet-700 to-violet-300";
        return (
          <div
            key={t.id}
            className={`grid grid-cols-[52px_1fr] gap-4 p-5 ${completed ? "opacity-60" : ""} ${
              reachedGoal ? "bg-gradient-to-r from-amber-500/10 to-transparent" : ""
            }`}
          >
            <div
              className={`grid h-[52px] w-[52px] place-items-center rounded-2xl text-2xl ${reachedGoal ? "bg-amber-500/15" : "bg-theme-hover"}`}
              aria-hidden="true"
            >
              {targetIcon(t)}
            </div>
            <div className="min-w-0">
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2">
                  {!completed && (
                    <button
                      onClick={() => onSetPrimary(t.id)}
                      aria-pressed={isPrimary}
                      aria-label={`${isPrimary ? "Principal" : "Definir como principal"}: ${t.name}`}
                      title={isPrimary ? "Principal — aparece no Dashboard" : "Definir como principal (aparece no Dashboard)"}
                      className={`shrink-0 text-xl leading-none ${isPrimary ? "text-amber-500 hover:text-amber-400" : "text-theme-4 hover:text-amber-500"}`}
                    >
                      ★
                    </button>
                  )}
                  <span className="truncate text-base font-semibold text-theme-1">{t.name}</span>
                  {rank !== undefined && (
                    <span
                      className="shrink-0 rounded-md bg-theme-hover px-1.5 py-0.5 font-mono text-[11px] font-bold text-violet-300"
                      title="Posição na fila de prioridades — o saldo cobre primeiro o #1, depois o #2…"
                    >
                      #{rank}
                    </span>
                  )}
                </div>
                <div className="flex shrink-0 gap-1.5">
                  <button
                    onClick={() => onEdit(t)}
                    aria-label={`Editar ${t.name}`}
                    title="Editar"
                    className="grid h-7 w-7 place-items-center rounded-lg bg-theme-hover text-xs text-theme-3 hover:text-violet-300"
                  >
                    ✎
                  </button>
                  <button
                    onClick={() => onDelete(t)}
                    aria-label={`Excluir ${t.name}`}
                    title="Excluir"
                    className="grid h-7 w-7 place-items-center rounded-lg bg-theme-hover text-xs text-theme-3 hover:text-rose-400"
                  >
                    ✕
                  </button>
                </div>
              </div>

              <div className="my-2.5 flex items-center gap-3">
                <div className="h-2 flex-1 overflow-hidden rounded-full bg-theme-hover">
                  <div className={`h-full rounded-full bg-gradient-to-r transition-all ${bar}`} style={{ width: `${Math.min(100, Math.max(0, t.pct))}%` }} />
                </div>
                <span className="min-w-[42px] text-right font-mono text-sm font-bold text-theme-1">{Math.floor(t.pct)}%</span>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs text-theme-3">
                  {completed ? (
                    <strong className="text-sm font-semibold text-theme-1">{fmt(t.targetValue)}</strong>
                  ) : (
                    <>
                      <strong className="mr-1 text-sm font-semibold text-theme-1">{fmt(t.allocated)}</strong>
                      de {fmt(t.targetValue)}
                    </>
                  )}
                </span>
                <StatusBadges t={t} />
              </div>

              {!completed && avg && (
                <div
                  className="mt-2 text-xs text-theme-3"
                  title="Mês atual + o que falta para este item e para os que estão na frente da fila, dividido pelo lucro médio dos últimos 12 meses fechados."
                >
                  Previsão:{" "}
                  <strong className="text-theme-1">
                    {forecastLabel(t.cumulativeNeeded, avg, t.kind === "goal" ? "meta atingida" : "compra atingida")}
                  </strong>
                </div>
              )}

              {t.kind === "purchase" && (
                <button
                  onClick={() => onToggleCompleted(t)}
                  className={`mt-3 w-full rounded-xl border py-2 text-sm font-semibold ${
                    completed
                      ? "border-theme-border text-theme-3 hover:border-violet-400 hover:text-theme-1"
                      : "border-emerald-500/40 bg-emerald-500/10 text-emerald-400 hover:bg-emerald-500/20"
                  }`}
                >
                  {completed ? "Reabrir compra" : "✓ Compra concluída"}
                </button>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}
