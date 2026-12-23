import { useEffect, useMemo, useState } from "react";
import { ConfirmModal } from "../components/ConfirmModal";
import { TargetList } from "../components/TargetList";
import { TargetFormData, TargetModal } from "../components/TargetModal";
import { useToast } from "../context/ToastContext";
import { useActiveProfile } from "../hooks/useActiveProfile";
import { api, MonthlyAverage, Target, TargetKind, TargetsOverview } from "../lib/api";
import { forecastLabel } from "../lib/forecast";
import { centsSign, fmt } from "../lib/format";
import { isCompleted } from "../lib/targets";
import { logger } from "../logger";

function Stat({ icon, label, value, accent }: { icon: string; label: string; value: string; accent?: boolean }) {
  return (
    <div className="flex items-center gap-3.5 rounded-2xl border border-theme-border bg-theme-surface px-5 py-4">
      <div className={`grid h-12 w-12 shrink-0 place-items-center rounded-2xl text-[22px] ${accent ? "bg-emerald-500/15" : "bg-theme-hover"}`} aria-hidden="true">
        {icon}
      </div>
      <div className="min-w-0">
        <div className="text-xs text-theme-3">{label}</div>
        <div className="mt-1 truncate text-2xl font-semibold text-theme-1">{value}</div>
      </div>
    </div>
  );
}

/**
 * "Todos os objetivos juntos": soma dos itens ativos contra o saldo inteiro. Os cards comparam
 * cada item sozinho com o caixa todo; esta linha mostra se tudo cabe ao mesmo tempo.
 */
function OverviewLine({ overview, avg }: { overview: TargetsOverview; avg: MonthlyAverage | null }) {
  const covered = centsSign(overview.missing) <= 0;
  return (
    <section
      className="rounded-2xl border border-theme-border bg-theme-surface px-5 py-4"
      title="Cada card compara a meta/compra sozinha com o saldo inteiro. Esta linha soma todas as metas e compras em aberto (compras concluídas ficam de fora) e mostra se o caixa cobre tudo ao mesmo tempo."
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold text-theme-1">
          Todos os objetivos juntos <span className="text-xs font-normal text-theme-4" aria-hidden="true">ⓘ</span>
        </h2>
        {covered ? (
          <span className="flex flex-wrap gap-1.5">
            <span className="whitespace-nowrap rounded-lg bg-emerald-500/15 px-2.5 py-1 text-xs font-bold text-emerald-400">✓ o caixa cobre todos os objetivos</span>
            {centsSign(overview.surplus) > 0 && (
              <span className="whitespace-nowrap rounded-lg bg-emerald-500/15 px-2.5 py-1 text-xs font-bold text-emerald-400">+ {fmt(overview.surplus)}</span>
            )}
          </span>
        ) : (
          <span className="whitespace-nowrap rounded-lg bg-rose-500/15 px-2.5 py-1 text-xs font-bold text-rose-400">faltam {fmt(overview.missing)}</span>
        )}
      </div>
      <div className="my-2.5 flex items-center gap-3">
        <div className="h-2 flex-1 overflow-hidden rounded-full bg-theme-hover">
          <div
            className={`h-full rounded-full bg-gradient-to-r transition-all ${covered ? "from-emerald-600 to-emerald-400" : "from-violet-700 to-violet-300"}`}
            style={{ width: `${Math.min(100, Math.max(0, overview.pct))}%` }}
          />
        </div>
        <span className="min-w-[42px] text-right font-mono text-sm font-bold text-theme-1">{Math.floor(overview.pct)}%</span>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-theme-3">
        <span>
          <strong className="mr-1 text-sm font-semibold text-theme-1">{fmt(overview.saldo)}</strong>
          em caixa de {fmt(overview.totalValue)}
        </span>
        {!covered && avg && (
          <span title="Mês atual + o que falta para todos os objetivos juntos, dividido pelo lucro médio dos últimos 12 meses fechados.">
            Previsão para tudo: <strong className="text-theme-1">{forecastLabel(overview.missing, avg, "objetivos atingidos")}</strong>
          </span>
        )}
      </div>
    </section>
  );
}

export function ComprasEMetas() {
  const { profile } = useActiveProfile();
  const toast = useToast();
  // Todos os itens do perfil, em ordem de cadastro (ativos) com as compras concluídas no fim.
  const [targets, setTargets] = useState<Target[]>([]);
  const [overview, setOverview] = useState<TargetsOverview | null>(null);
  const [avg, setAvg] = useState<MonthlyAverage | null>(null);
  const [modal, setModal] = useState<{ kind: TargetKind; editing: Target | null } | null>(null);
  const [deleting, setDeleting] = useState<Target | null>(null);
  // Compra aguardando confirmação de "✓ Compra concluída" (reabrir não pede confirmação).
  const [completing, setCompleting] = useState<Target | null>(null);

  async function reload() {
    if (!profile) return;
    try {
      const [list, totals] = await Promise.all([api.targets.list(profile.id), api.targets.overview(profile.id)]);
      setTargets(list);
      setOverview(totals);
    } catch (err) {
      logger.error("falha ao carregar metas/compras", err);
    }
  }

  useEffect(() => {
    reload();
    if (!profile) return;
    api.reports
      .getMonthlyAverage(profile.id)
      .then(setAvg)
      .catch((err) => logger.error("falha ao carregar média mensal para a previsão", err));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [profile]);

  const goals = useMemo(() => targets.filter((t) => t.kind === "goal"), [targets]);
  const purchases = useMemo(() => targets.filter((t) => t.kind === "purchase"), [targets]);
  const activeTotal = overview?.totalValue ?? 0;
  const saldo = overview?.saldo ?? avg?.currentSaldo ?? 0;

  async function handleSubmit(data: TargetFormData) {
    if (!profile || !modal) return;
    if (modal.editing) {
      await api.targets.update({ id: modal.editing.id, ...data });
    } else {
      await api.targets.create({ userId: profile.id, kind: modal.kind, ...data });
    }
    await reload();
  }

  async function confirmDelete() {
    if (!deleting) return;
    const target = deleting;
    setDeleting(null);
    try {
      await api.targets.delete(target.id);
      await reload();
    } catch (err) {
      logger.error("falha ao remover meta/compra", err);
      toast.show("Não foi possível excluir.", "error");
    }
  }

  async function handleSetPrimary(id: number) {
    try {
      await api.targets.setPrimary(id);
      await reload();
    } catch (err) {
      logger.error("falha ao definir meta/compra principal", err);
      toast.show("Não foi possível definir como principal.", "error");
    }
  }

  function handleToggleCompleted(target: Target) {
    if (isCompleted(target)) void setCompletedState(target, false);
    else setCompleting(target);
  }

  async function confirmCompleted() {
    if (!completing) return;
    const target = completing;
    setCompleting(null);
    await setCompletedState(target, true);
  }

  async function setCompletedState(target: Target, completing: boolean) {
    try {
      await api.targets.setCompleted(target.id, completing);
      await reload();
      toast.show(completing ? `"${target.name}" marcada como comprada.` : `"${target.name}" reaberta.`, "success");
    } catch (err) {
      logger.error("falha ao concluir/reabrir compra", err);
      toast.show("Não foi possível atualizar a compra.", "error");
    }
  }

  const sectionHeader = (title: string, kind: TargetKind) => (
    <div className="flex items-center justify-between border-b border-theme-border px-5 py-4">
      <h2 className="text-base font-semibold text-theme-1">{title}</h2>
      <button onClick={() => setModal({ kind, editing: null })} className="text-sm font-semibold text-violet-300 hover:text-violet-400">
        ＋ Adicionar {kind === "goal" ? "meta" : "compra"}
      </button>
    </div>
  );

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold text-theme-1">Metas &amp; Compras</h1>
          <p className="mt-1.5 text-sm text-theme-3">Planeje seus objetivos e acompanhe seu progresso.</p>
        </div>
        <div className="flex flex-wrap gap-2.5">
          <button
            onClick={() => setModal({ kind: "purchase", editing: null })}
            className="rounded-xl border border-theme-border bg-theme-surface px-4 py-2.5 text-sm font-semibold text-violet-300 hover:border-violet-400"
          >
            ＋ Nova compra
          </button>
          <button
            onClick={() => setModal({ kind: "goal", editing: null })}
            className="rounded-xl bg-gradient-to-br from-violet-700 to-violet-400 px-4 py-2.5 text-sm font-bold text-theme-bg transition hover:brightness-110"
          >
            ＋ Nova meta
          </button>
        </div>
      </div>

      <div className="grid grid-cols-[repeat(auto-fit,minmax(200px,1fr))] gap-3.5">
        <Stat icon="🎯" label="Metas" value={String(goals.length)} />
        <Stat icon="🛒" label="Compras" value={String(purchases.filter((p) => !isCompleted(p)).length)} />
        <Stat icon="📊" label="Valor total" value={fmt(activeTotal)} />
        <Stat icon="✅" label="Valor acumulado" value={fmt(saldo)} accent />
      </div>

      {overview && overview.count > 0 && <OverviewLine overview={overview} avg={avg} />}

      <div className="grid grid-cols-[repeat(auto-fit,minmax(340px,1fr))] items-start gap-4">
        <section className="rounded-2xl border border-theme-border bg-theme-surface">
          {sectionHeader("Metas de longo prazo", "goal")}
          <TargetList
            targets={goals}
            avg={avg}
            onEdit={(t) => setModal({ kind: "goal", editing: t })}
            onDelete={setDeleting}
            onSetPrimary={handleSetPrimary}
            onToggleCompleted={handleToggleCompleted}
            emptyLabel="Nenhuma meta ainda."
          />
        </section>
        <section className="rounded-2xl border border-theme-border bg-theme-surface">
          {sectionHeader("Compras futuras", "purchase")}
          <TargetList
            targets={purchases}
            avg={avg}
            onEdit={(t) => setModal({ kind: "purchase", editing: t })}
            onDelete={setDeleting}
            onSetPrimary={handleSetPrimary}
            onToggleCompleted={handleToggleCompleted}
            emptyLabel="Nenhuma compra ainda."
          />
        </section>
      </div>

      <TargetModal open={!!modal} kind={modal?.kind ?? "goal"} editing={modal?.editing ?? null} onClose={() => setModal(null)} onSubmit={handleSubmit} />
      <ConfirmModal
        open={!!deleting}
        title={deleting?.kind === "purchase" ? "Excluir compra?" : "Excluir meta?"}
        message={`"${deleting?.name ?? ""}" será excluída.`}
        confirmLabel="Excluir"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setDeleting(null)}
      />
      <ConfirmModal
        open={!!completing}
        title="Marcar compra como concluída?"
        message={`"${completing?.name ?? ""}" fica marcada como comprada e sai do progresso e da soma de "Todos os objetivos juntos" (não cria nenhum lançamento). Dá para reabrir depois.`}
        confirmLabel="Marcar como concluída"
        onConfirm={confirmCompleted}
        onCancel={() => setCompleting(null)}
      />
    </div>
  );
}
