import { useEffect, useMemo, useState } from "react";
import { ConfirmModal } from "../components/ConfirmModal";
import { PriorityModal } from "../components/PriorityModal";
import { TargetList } from "../components/TargetList";
import { TargetFormData, TargetModal } from "../components/TargetModal";
import { useToast } from "../context/ToastContext";
import { useActiveProfile } from "../hooks/useActiveProfile";
import { api, MonthlyAverage, Target, TargetKind } from "../lib/api";
import { fmt } from "../lib/format";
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

export function ComprasEMetas() {
  const { profile } = useActiveProfile();
  const toast = useToast();
  // Todos os itens do perfil, na ordem da fila (ativos) com as compras concluídas no fim.
  const [targets, setTargets] = useState<Target[]>([]);
  const [avg, setAvg] = useState<MonthlyAverage | null>(null);
  const [modal, setModal] = useState<{ kind: TargetKind; editing: Target | null } | null>(null);
  const [deleting, setDeleting] = useState<Target | null>(null);
  const [ordering, setOrdering] = useState(false);
  // Compra aguardando confirmação de "✓ Compra concluída" (reabrir não pede confirmação).
  const [completing, setCompleting] = useState<Target | null>(null);

  async function reload() {
    if (!profile) return;
    try {
      setTargets(await api.targets.list(profile.id));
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
  const queue = useMemo(() => targets.filter((t) => !isCompleted(t)), [targets]);
  const rankOf = useMemo(() => new Map(queue.map((t, i) => [t.id, i + 1])), [queue]);
  const activeTotal = queue.reduce((sum, t) => sum + t.targetValue, 0);
  const saldo = targets[0]?.currentSaldo ?? avg?.currentSaldo ?? 0;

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
      toast.show(completing ? `"${target.name}" marcada como comprada.` : `"${target.name}" reaberta no fim da fila.`, "success");
    } catch (err) {
      logger.error("falha ao concluir/reabrir compra", err);
      toast.show("Não foi possível atualizar a compra.", "error");
    }
  }

  async function handleReorder(orderedIds: number[]) {
    if (!profile) return;
    // Recarrega só no sucesso: recarregar após uma falha gera uma `queue` nova, e o
    // PriorityModal (efeito em [open, queue]) apagaria o erro e a ordem que o usuário montou.
    // O erro é relançado pro modal mostrar.
    await api.targets.reorder(profile.id, orderedIds);
    await reload();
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
            onClick={() => setOrdering(true)}
            disabled={queue.length < 2}
            title={queue.length < 2 ? "Cadastre ao menos dois itens ativos para ordenar" : "Definir em que ordem o saldo cobre metas e compras"}
            className="rounded-xl border border-theme-border bg-theme-surface px-4 py-2.5 text-sm font-semibold text-theme-2 hover:border-violet-400 hover:text-theme-1 disabled:opacity-50 disabled:hover:border-theme-border disabled:hover:text-theme-2"
          >
            ⇅ Ordenar prioridades
          </button>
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

      <div className="grid grid-cols-[repeat(auto-fit,minmax(340px,1fr))] items-start gap-4">
        <section className="rounded-2xl border border-theme-border bg-theme-surface">
          {sectionHeader("Metas de longo prazo", "goal")}
          <TargetList
            targets={goals}
            rankOf={rankOf}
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
            rankOf={rankOf}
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
      <PriorityModal open={ordering} queue={queue} onClose={() => setOrdering(false)} onSubmit={handleReorder} />
      <ConfirmModal
        open={!!deleting}
        title={deleting?.kind === "purchase" ? "Excluir compra?" : "Excluir meta?"}
        message={
          deleting && !isCompleted(deleting)
            ? `"${deleting.name}" será excluída. O saldo reservado para ela passa para os próximos itens da fila.`
            : `"${deleting?.name ?? ""}" será excluída.`
        }
        confirmLabel="Excluir"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setDeleting(null)}
      />
      <ConfirmModal
        open={!!completing}
        title="Marcar compra como concluída?"
        message={`"${completing?.name ?? ""}" sai da fila de prioridades e o saldo reservado para ela passa para os próximos itens. Se reabrir depois, ela volta para o fim da fila.`}
        confirmLabel="Marcar como concluída"
        onConfirm={confirmCompleted}
        onCancel={() => setCompleting(null)}
      />
    </div>
  );
}
