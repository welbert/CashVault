import { useState } from "react";
import { YieldLaunch, YieldMonthStatus, YieldStatus } from "../../lib/api";
import { fmt, fmtDate } from "../../lib/format";
import { MONTH_NAMES } from "../../strings";
import { MoneyInput } from "../MoneyInput";

type Props = {
  status: YieldStatus;
  /** Um lançamento/edição/dispensa em andamento no Dashboard — botões desabilitados até ele terminar. */
  busy: boolean;
  onConfirm: (month: YieldMonthStatus, amount: number) => Promise<void>;
  onEdit: (launch: YieldLaunch, amount: number) => Promise<void>;
  /** Pede a confirmação de "Dispensar" o mês anterior (o ConfirmModal fica no Dashboard). */
  onDismiss: (month: YieldMonthStatus) => void;
};

type Editing = { kind: "adjust"; month: YieldMonthStatus; value: number } | { kind: "edit"; launch: YieldLaunch; value: number };

const PRIMARY_BTN =
  "rounded-md bg-gradient-to-br from-violet-700 to-violet-400 px-2 py-0.5 text-xs font-bold text-theme-bg transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:brightness-100";
const OUTLINE_BTN =
  "rounded-md border border-theme-border bg-theme-bg px-2 py-0.5 text-xs font-semibold text-theme-3 transition-colors hover:border-violet-400/50 hover:text-theme-1 disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:border-theme-border disabled:hover:text-theme-3";

function monthLabel(m: { year: number; month: number }) {
  return `${MONTH_NAMES[m.month - 1].toLowerCase()}/${m.year}`;
}

/**
 * Bloco de rendimento do card "Saldo em caixa": estimativa do mês corrente (com o
 * que ainda está em carência), mês anterior não lançado e confirmação/ajuste/edição.
 * O status "lançado" é derivado no backend (entrada com a tag configurada no mês).
 */
export function YieldSection({ status, busy: externalBusy, onConfirm, onEdit, onDismiss }: Props) {
  const [editing, setEditing] = useState<Editing | null>(null);
  const [localBusy, setLocalBusy] = useState(false);
  // o local cobre o clique até o Dashboard assumir; o externo sobrevive ao remount do grid no reload
  const busy = localBusy || externalBusy;
  const current = status.current;
  if (!current) return null;

  async function run(action: () => Promise<void>) {
    if (busy) return;
    setLocalBusy(true);
    try {
      await action();
      setEditing(null);
    } finally {
      setLocalBusy(false);
    }
  }

  if (editing) {
    const label = editing.kind === "adjust" ? `Valor real (${monthLabel(editing.month)})` : "Valor do rendimento";
    return (
      <div className="flex flex-wrap items-center gap-1.5 py-1 text-xs text-theme-3">
        <span>{label}:</span>
        <MoneyInput
          value={editing.value}
          onChange={(value) => setEditing({ ...editing, value })}
          autoFocus
          className="w-28 rounded-md border border-theme-border bg-theme-bg px-2 py-1 text-xs text-theme-1 outline-none focus:border-violet-400"
        />
        <button
          className={PRIMARY_BTN}
          disabled={busy || editing.value <= 0}
          onClick={() =>
            run(() => (editing.kind === "adjust" ? onConfirm(editing.month, editing.value) : onEdit(editing.launch, editing.value)))
          }
        >
          Salvar
        </button>
        <button className={OUTLINE_BTN} disabled={busy} onClick={() => setEditing(null)}>
          Cancelar
        </button>
      </div>
    );
  }

  const prev = status.previous;
  const locked = !current.canConfirm;
  const lockTitle = locked ? `Libera em ${fmtDate(current.lastDay)}, último dia do mês — até lá o rendimento ainda está crescendo.` : undefined;
  const estimateTitle = status.fetchFailed
    ? "Sem conexão para atualizar a taxa CDI — estimativa com a última taxa conhecida."
    : current.estimated
      ? "Dias ainda sem taxa publicada usam a última taxa CDI conhecida."
      : undefined;

  return (
    <div className="flex flex-col gap-1.5 py-1 text-xs text-theme-3">
      {prev && (
        <div className="flex flex-wrap items-center gap-1.5 rounded-lg border border-amber-400/30 bg-amber-400/10 px-2 py-1">
          {prev.recognized > 0 ? (
            <span>
              Rendimento {monthLabel(prev)} não lançado: <b className="text-sm text-emerald-400">+{fmt(prev.recognized)}</b>
            </span>
          ) : (
            <span title="Sem taxa CDI para estimar — use Ajustar para lançar o valor creditado pelo banco.">
              Rendimento {monthLabel(prev)} não lançado (taxa CDI indisponível)
            </span>
          )}
          {prev.recognized > 0 && (
            <button className={PRIMARY_BTN} disabled={busy} onClick={() => run(() => onConfirm(prev, prev.recognized))}>
              Confirmar
            </button>
          )}
          <button className={OUTLINE_BTN} disabled={busy} onClick={() => setEditing({ kind: "adjust", month: prev, value: prev.recognized })}>
            Ajustar
          </button>
          <button className={OUTLINE_BTN} disabled={busy} onClick={() => onDismiss(prev)}>
            Dispensar
          </button>
        </div>
      )}

      {current.launched ? (
        <div className="flex flex-wrap items-center gap-1.5">
          <span>
            Rendimento: <b className="text-sm text-emerald-400">+{fmt(current.launched.amount)}</b> ✓ lançado
          </span>
          <button
            className={OUTLINE_BTN}
            disabled={busy}
            onClick={() => setEditing({ kind: "edit", launch: current.launched!, value: current.launched!.amount })}
          >
            Editar
          </button>
        </div>
      ) : !status.ratesAvailable ? (
        <div className="flex flex-wrap items-center gap-1.5">
          <span title="O app busca a taxa CDI na API pública do Banco Central. Tenta de novo na próxima vez que o Dashboard carregar.">
            Rendimento: taxa CDI indisponível (sem conexão)
          </span>
          <span title={lockTitle ?? "Lançar à mão o valor creditado pelo banco."}>
            <button
              className={OUTLINE_BTN}
              disabled={locked || busy}
              onClick={() => setEditing({ kind: "adjust", month: current, value: 0 })}
            >
              Ajustar
            </button>
          </span>
        </div>
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-1.5">
            <span title={estimateTitle}>
              Rendimento estimado: <b className="text-sm text-emerald-400">+{fmt(current.recognized)}</b>
              {status.fetchFailed && <span className="ml-1 text-amber-600">≈</span>}
            </span>
            <span title={lockTitle}>
              <button
                className={PRIMARY_BTN}
                disabled={locked || busy || current.recognized <= 0}
                onClick={() => run(() => onConfirm(current, current.recognized))}
              >
                Confirmar
              </button>
            </span>
            <span title={lockTitle}>
              <button
                className={OUTLINE_BTN}
                disabled={locked || busy}
                onClick={() => setEditing({ kind: "adjust", month: current, value: current.recognized })}
              >
                Ajustar
              </button>
            </span>
          </div>
          {current.pending > 0 && (
            <div
              className="cursor-help text-theme-4"
              title="Rendimento de depósitos que ainda não completaram a carência. Só passa a contar se o dinheiro ficar até o fim da carência; se sair antes, esse valor se perde."
            >
              {fmt(current.pending)} em carência
            </div>
          )}
        </>
      )}
    </div>
  );
}
