import { open, save } from "@tauri-apps/plugin-dialog";
import { ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { AddTagPopover } from "../components/AddTagPopover";
import { TagPieChart } from "../components/charts/TagPieChart";
import { DeleteTransactionModal } from "../components/DeleteTransactionModal";
import { InstallmentGroupModal } from "../components/InstallmentGroupModal";
import { InvoiceModal } from "../components/InvoiceModal";
import { TagFilterPopover } from "../components/TagFilterPopover";
import { TagIcon } from "../components/TagModal";
import { TransactionModal } from "../components/TransactionModal";
import { useToast } from "../context/ToastContext";
import { useActiveProfile } from "../hooks/useActiveProfile";
import { api, TagAmount, TagWithUsage, Transaction, TransactionKind } from "../lib/api";
import { fmt, fmtDate, localIsoDate } from "../lib/format";
import { currentMonthLabel, Period, periodFileSuffix, periodRange, ROLLING_DAYS, RollingDays } from "../lib/period";
import { DEFAULT_TAG_COLOR } from "../lib/tagColors";
import { logger } from "../logger";
import { MONTH_NAMES } from "../strings";

type Tab = "todas" | TransactionKind;
type PeriodChoice = "current" | `${RollingDays}` | "custom";

/** Linha da lista: lançamento avulso ou uma fatura inteira (itens agrupados por invoice_id). */
type ListEntry =
  | { kind: "tx"; t: Transaction }
  | { kind: "invoice"; invoiceId: number; name: string; items: Transaction[] };

type DayGroup = { date: string; net: number; entries: ListEntry[] };

const WEEKDAYS = ["Dom", "Seg", "Ter", "Qua", "Qui", "Sex", "Sáb"];

/** Busca sem caixa nem acento ("alimentacao" acha "Alimentação"). */
function normalize(s: string): string {
  return s
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

function parseIso(iso: string): Date {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d);
}

/** "Hoje · 22/12", "Ontem · 21/12", "Seg · 15/12" (com o ano quando não é o corrente). */
function dayLabel(iso: string, today: Date): string {
  const date = parseIso(iso);
  const diff = Math.round((new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime() - date.getTime()) / 86_400_000);
  const name = diff === 0 ? "Hoje" : diff === 1 ? "Ontem" : diff === -1 ? "Amanhã" : WEEKDAYS[date.getDay()];
  const suffix = date.getFullYear() === today.getFullYear() ? fmtDate(iso) : `${fmtDate(iso)}/${date.getFullYear()}`;
  return `${name} · ${suffix}`;
}

function signedAmount(t: Transaction): number {
  return t.type === "in" ? t.amount : -t.amount;
}

/** "− R$ 10,00" / "R$ 10,00" (sinal fora do "R$", como no resto da tela). */
function fmtSigned(n: number): string {
  return `${n < 0 ? "− " : ""}${fmt(Math.abs(n))}`;
}

function plural(n: number, singular: string, pluralForm = `${singular}s`) {
  return `${n} ${n === 1 ? singular : pluralForm}`;
}

export function Movimentacoes() {
  const { profile } = useActiveProfile();
  const toast = useToast();
  const now = new Date();
  const today = localIsoDate(now);

  const [periodChoice, setPeriodChoice] = useState<PeriodChoice>("current");
  const [customYear, setCustomYear] = useState(now.getFullYear());
  const [customMonth, setCustomMonth] = useState<number | null>(now.getMonth() + 1);
  const period: Period = useMemo(() => {
    if (periodChoice === "current") return { mode: "current" };
    if (periodChoice === "custom") return { mode: "month", year: customYear, month: customMonth };
    return { mode: "rolling", days: Number(periodChoice) as RollingDays };
  }, [periodChoice, customYear, customMonth]);
  // `today` na dependência: a janela "30 dias" avança se a tela ficar aberta de um dia pro outro
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const range = useMemo(() => periodRange(period), [period, today]);

  const [transactions, setTransactions] = useState<Transaction[]>([]);
  const [yearsWithData, setYearsWithData] = useState<number[]>([]);
  const [availableTags, setAvailableTags] = useState<TagWithUsage[]>([]);
  const [loading, setLoading] = useState(true);
  const loadSeq = useRef(0);

  const [tab, setTab] = useState<Tab>("todas");
  const [query, setQuery] = useState("");
  const [filterTagIds, setFilterTagIds] = useState<number[]>([]);
  const [filterNoTag, setFilterNoTag] = useState(false);
  const [expandedInvoices, setExpandedInvoices] = useState<Set<number>>(new Set());
  const [taggingId, setTaggingId] = useState<number | null>(null);
  // Chip "+ Adicionar tag" da linha com o popover aberto (só uma por vez).
  const addTagChipRef = useRef<HTMLButtonElement>(null);

  const [modal, setModal] = useState<{ kind: TransactionKind; editing: Transaction | null } | null>(null);
  const [viewGroupId, setViewGroupId] = useState<number | null>(null);
  const [viewInvoiceId, setViewInvoiceId] = useState<number | null>(null);
  const [deletingTx, setDeletingTx] = useState<Transaction | null>(null);
  const [exporting, setExporting] = useState(false);
  const [importing, setImporting] = useState(false);

  /**
   * Recarrega o período inteiro (sem filtro de aba/busca/tag — esses são aplicados aqui na
   * tela, pra KPIs e gráfico seguirem só o período). O "Carregando..." só aparece na troca
   * de período: depois de salvar algo a lista é trocada sem piscar (e popovers abertos
   * não são desmontados).
   */
  async function reload(showSpinner = false) {
    if (!profile) return;
    const seq = ++loadSeq.current;
    if (showSpinner) setLoading(true);
    try {
      const [result, years, tags] = await Promise.all([
        api.transactions.list({ userId: profile.id, startDate: range.start, endDate: range.end }),
        api.transactions.yearsWithData(profile.id),
        api.tags.list(profile.id),
      ]);
      if (seq !== loadSeq.current) return; // resposta de um período antigo
      setTransactions(result);
      setYearsWithData(years);
      setAvailableTags(tags);
    } catch (err) {
      logger.error("falha ao listar movimentações", err);
    } finally {
      if (seq === loadSeq.current) setLoading(false);
    }
  }

  useEffect(() => {
    reload(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [profile, range.start, range.end]);

  const reloadSilently = () => reload(false);

  // ---------- derivados do período (independentes de aba/busca/tag) ----------

  const stats = useMemo(() => {
    let inSum = 0,
      outSum = 0,
      inCount = 0,
      outCount = 0,
      inPrev = 0,
      outPrev = 0,
      untagged = 0;
    let biggestOut: Transaction | null = null;
    const byTag = new Map<string, { amount: TagAmount; key: number | "none" }>();
    const invoiceItemCount = new Map<number, number>();
    for (const t of transactions) {
      if (t.invoiceId != null) invoiceItemCount.set(t.invoiceId, (invoiceItemCount.get(t.invoiceId) ?? 0) + 1);
      if (t.tags.length === 0) untagged++;
      const previsto = t.date > today;
      if (t.type === "in") {
        if (previsto) inPrev += t.amount;
        else {
          inSum += t.amount;
          inCount++;
        }
        continue;
      }
      if (previsto) {
        outPrev += t.amount;
        continue;
      }
      outSum += t.amount;
      outCount++;
      if (!biggestOut || t.amount > biggestOut.amount) biggestOut = t;
      // lançamento com N tags conta o valor cheio em cada uma (mesma regra do tag_breakdown do Dashboard)
      const buckets: { key: number | "none"; amount: TagAmount }[] =
        t.tags.length === 0
          ? [{ key: "none", amount: { label: "Sem tag", icon: null, color: null, total: 0 } }]
          : t.tags.map((tag) => ({ key: tag.id, amount: { label: tag.name, icon: tag.icon, color: tag.color, total: 0 } }));
      for (const b of buckets) {
        const k = String(b.key);
        const entry = byTag.get(k) ?? b;
        entry.amount.total += t.amount;
        byTag.set(k, entry);
      }
    }
    const chart = [...byTag.values()].sort((a, b) => b.amount.total - a.amount.total);
    return { inSum, outSum, inCount, outCount, inPrev, outPrev, untagged, biggestOut, chart, invoiceItemCount };
  }, [transactions, today]);

  // ---------- filtros da lista ----------

  const filtered = useMemo(() => {
    const q = normalize(query.trim());
    const tagFilterOn = filterTagIds.length > 0 || filterNoTag;
    return transactions.filter((t) => {
      if (tab !== "todas" && t.type !== tab) return false;
      if (tagFilterOn) {
        const matchNoTag = filterNoTag && t.tags.length === 0;
        const matchTag = t.tags.some((tag) => filterTagIds.includes(tag.id));
        if (!matchNoTag && !matchTag) return false;
      }
      if (q) {
        const haystack = normalize([t.name, t.invoiceName ?? "", ...t.tags.map((tag) => tag.name)].join(" "));
        if (!haystack.includes(q)) return false;
      }
      return true;
    });
  }, [transactions, tab, query, filterTagIds, filterNoTag]);

  const days: DayGroup[] = useMemo(() => {
    const result: DayGroup[] = [];
    let current: DayGroup | null = null;
    let invoicesOfDay = new Map<number, Extract<ListEntry, { kind: "invoice" }>>();
    for (const t of filtered) {
      if (!current || current.date !== t.date) {
        current = { date: t.date, net: 0, entries: [] };
        invoicesOfDay = new Map();
        result.push(current);
      }
      current.net += signedAmount(t);
      if (t.invoiceId != null) {
        const existing = invoicesOfDay.get(t.invoiceId);
        if (existing) existing.items.push(t);
        else {
          const entry: Extract<ListEntry, { kind: "invoice" }> = { kind: "invoice", invoiceId: t.invoiceId, name: t.invoiceName ?? "Fatura", items: [t] };
          invoicesOfDay.set(t.invoiceId, entry);
          current.entries.push(entry);
        }
      } else {
        current.entries.push({ kind: "tx", t });
      }
    }
    return result;
  }, [filtered]);

  // ---------- ações ----------

  function toggleFilterTag(id: number) {
    setFilterTagIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  }

  function clearTagFilter() {
    setFilterTagIds([]);
    setFilterNoTag(false);
  }

  function toggleInvoice(id: number) {
    setExpandedInvoices((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  async function handleCreate(input: { name: string; date: string; amount: number; tagIds: number[] }) {
    if (!profile || !modal) return;
    await api.transactions.create({ userId: profile.id, kind: modal.kind, ...input });
    await reloadSilently();
  }

  async function handleCreateInstallments(input: {
    name: string;
    firstDate: string;
    totalAmount: number;
    installmentCount: number;
    tagIds: number[];
  }) {
    if (!profile) return;
    await api.transactions.createInstallmentPurchase({ userId: profile.id, ...input });
    await reloadSilently();
  }

  async function handleUpdate(input: { kind: TransactionKind; name: string; date: string; amount: number; tagIds: number[] }) {
    if (!modal?.editing) return;
    // só manda o tipo quando mudou: assim os bloqueios de troca (backend) não pesam numa edição comum
    const kind = input.kind !== modal.editing.type ? input.kind : undefined;
    await api.transactions.update({ id: modal.editing.id, ...input, kind });
    await reloadSilently();
  }

  async function handleRenameGroup(groupId: number, name: string) {
    await api.transactions.renameInstallmentGroup(groupId, name);
    await reloadSilently();
  }

  async function handleCreateTag(name: string): Promise<TagWithUsage> {
    if (!profile) throw new Error("Nenhum perfil ativo");
    const id = await api.tags.create(profile.id, name);
    setAvailableTags(await api.tags.list(profile.id));
    return { id, name, icon: null, color: DEFAULT_TAG_COLOR, usageCount: 0 };
  }

  async function handleSetTags(id: number, tagIds: number[]) {
    await api.transactions.setTags(id, tagIds);
    await reloadSilently();
  }

  async function deleteSingle() {
    if (!deletingTx) return;
    try {
      await api.transactions.delete(deletingTx.id);
      await reloadSilently();
    } catch (err) {
      logger.error("falha ao remover lançamento", err);
      toast.show("Não foi possível remover o lançamento.", "error");
    } finally {
      setDeletingTx(null);
    }
  }

  async function deleteWholeGroup() {
    if (!deletingTx?.installmentGroupId) return;
    try {
      await api.transactions.deleteInstallmentGroup(deletingTx.installmentGroupId);
      await reloadSilently();
    } catch (err) {
      logger.error("falha ao remover parcelas", err);
      toast.show("Não foi possível remover as parcelas.", "error");
    } finally {
      setDeletingTx(null);
    }
  }

  async function handleExport() {
    if (!profile) return;
    const path = await save({
      title: "Exportar movimentações",
      defaultPath: `movimentacoes-${periodFileSuffix(period)}.csv`,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (!path) return;
    setExporting(true);
    try {
      // mesmo intervalo da lista (o CSV segue o período, não a aba/busca/tag)
      const count = await api.export.transactionsCsv({ path, userId: profile.id, startDate: range.start, endDate: range.end });
      toast.show(`CSV exportado com ${plural(count, "lançamento")}.`, "success");
    } catch (err) {
      logger.error("falha ao exportar CSV", err);
      toast.show("Não foi possível exportar o CSV.", "error");
    } finally {
      setExporting(false);
    }
  }

  async function handleImport() {
    if (!profile) return;
    const path = await open({
      title: "Importar movimentações",
      multiple: false,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (!path || Array.isArray(path)) return;
    setImporting(true);
    try {
      const result = await api.import.transactionsCsv({ path, userId: profile.id });
      if (result.errors.length > 0) {
        logger.error("erros ao importar CSV", result.errors);
      }
      const errorSuffix =
        result.errors.length > 0 ? ` (${result.errors.length} linha${result.errors.length === 1 ? "" : "s"} com erro — veja os logs)` : "";
      toast.show(
        `${result.imported} lançamento${result.imported === 1 ? "" : "s"} importado${result.imported === 1 ? "" : "s"}.${errorSuffix}`,
        result.errors.length > 0 ? "error" : "success",
      );
      await reloadSilently();
    } catch (err) {
      logger.error("falha ao importar CSV", err);
      toast.show("Não foi possível importar o CSV.", "error");
    } finally {
      setImporting(false);
    }
  }

  const years = Array.from(new Set([...yearsWithData, now.getFullYear(), customYear])).sort((a, b) => a - b);
  const saldo = stats.inSum - stats.outSum;
  const topCategory = stats.chart.find((c) => c.key !== "none");
  const tagFilterCount = filterTagIds.length + (filterNoTag ? 1 : 0);

  const fieldClass = "h-10 rounded-full border border-theme-border bg-theme-surface px-4 text-sm text-theme-1 outline-none hover:border-violet-400 focus:border-violet-400";
  const headerBtn =
    "rounded-lg border border-theme-border bg-theme-surface px-4 py-2 text-sm font-semibold text-theme-1 hover:border-violet-400 disabled:opacity-60";

  // ---------- linhas ----------

  function renderTxRow(t: Transaction, sub = false) {
    const isInvoiceItem = t.invoiceId != null;
    const previsto = t.date > today;
    const firstTag = t.tags[0];
    const hasGroup = t.installmentGroupId != null && t.installmentIndex != null && t.installmentCount != null;
    const invoiceParcela =
      t.invoiceInstallmentIndex != null && t.invoiceInstallmentCount != null ? `${t.invoiceInstallmentIndex}/${t.invoiceInstallmentCount}` : null;
    return (
      <div
        key={t.id}
        role="listitem"
        className={`relative flex items-center gap-3 border-t border-theme-border py-3 pr-5 transition-colors hover:bg-theme-raised ${
          sub ? "bg-theme-bg/40 pl-12" : "pl-5"
        }`}
      >
        <div className={`flex min-w-0 flex-1 items-center gap-3 ${previsto ? "opacity-60" : ""}`}>
          {firstTag ? (
            <TagIcon icon={firstTag.icon} color={firstTag.color} size={sub ? "xs" : "sm"} />
          ) : (
            <span
              aria-hidden="true"
              className={`grid shrink-0 place-items-center rounded-full ${sub ? "h-6 w-6 text-xs" : "h-9 w-9 text-base"} ${
                t.type === "in" ? "bg-emerald-500/15 text-emerald-400" : "bg-rose-500/15 text-rose-400"
              }`}
            >
              {t.type === "in" ? "↓" : "↑"}
            </span>
          )}
          <div className="min-w-0 flex-1">
            <div className="truncate text-sm font-medium text-theme-1">
              {t.name}
              {hasGroup && (
                <button
                  onClick={() => setViewGroupId(t.installmentGroupId)}
                  className="ml-1 font-mono text-[11px] text-theme-4 underline decoration-dotted hover:text-violet-300"
                  title="Ver todas as parcelas"
                >
                  · {t.installmentIndex}/{t.installmentCount}
                </button>
              )}
              {invoiceParcela && <span className="ml-1 font-mono text-[11px] text-theme-4">· {invoiceParcela}</span>}
            </div>
            <div className="flex items-center gap-1.5 font-mono text-[11px] text-theme-4">
              {fmtDate(t.date)}
              {previsto && (
                <span className="rounded-full bg-violet-500/15 px-1.5 py-px font-sans text-[10px] font-semibold text-violet-300" title="Data futura: ainda não aconteceu">
                  previsto
                </span>
              )}
            </div>
          </div>
          <div className="hidden max-w-[40%] flex-wrap justify-end gap-1 sm:flex">
            {t.tags.map((tag) => (
              <span key={tag.id} className="rounded-full bg-theme-hover px-2 py-0.5 text-[11px] text-theme-3">
                {tag.icon && <span aria-hidden="true">{tag.icon} </span>}
                {tag.name}
              </span>
            ))}
          </div>
        </div>
        {t.tags.length === 0 && !isInvoiceItem && (
          <div className="relative shrink-0">
            <button
              // o chip conta como "dentro" do popover (anchorRef): o mousedown nele não fecha o
              // popover antes do click alternar, mas ainda chega ao document e fecha o filtro de tags
              ref={taggingId === t.id ? addTagChipRef : undefined}
              onClick={() => setTaggingId((cur) => (cur === t.id ? null : t.id))}
              className="rounded-full bg-amber-500/15 px-2.5 py-0.5 text-[11px] font-medium text-amber-400 hover:bg-amber-500/25"
            >
              + Adicionar tag
            </button>
            {taggingId === t.id && (
              <AddTagPopover
                tags={availableTags}
                onCreate={handleCreateTag}
                onSave={(ids) => handleSetTags(t.id, ids)}
                onClose={() => setTaggingId(null)}
                anchorRef={addTagChipRef}
              />
            )}
          </div>
        )}
        <span
          className={`shrink-0 whitespace-nowrap font-mono text-sm font-semibold ${t.type === "in" ? "text-emerald-400" : "text-rose-400"} ${
            previsto ? "opacity-60" : ""
          }`}
        >
          {t.type === "in" ? "+" : "−"} {fmt(t.amount)}
        </span>
        {sub ? (
          <span className="w-8 shrink-0" />
        ) : (
          <button
            onClick={() => setModal({ kind: t.type, editing: t })}
            className="grid h-8 w-8 shrink-0 place-items-center rounded-lg border border-theme-border text-theme-4 hover:border-violet-400 hover:text-theme-1"
            title="Editar"
            aria-label={`Editar ${t.name}`}
          >
            ✎
          </button>
        )}
      </div>
    );
  }

  function renderInvoiceRow(entry: Extract<ListEntry, { kind: "invoice" }>) {
    const expanded = expandedInvoices.has(entry.invoiceId);
    const total = entry.items.reduce((s, t) => s + t.amount, 0);
    const allItems = stats.invoiceItemCount.get(entry.invoiceId) ?? entry.items.length;
    const previsto = entry.items[0].date > today;
    const countLabel = entry.items.length === allItems ? plural(allItems, "item", "itens") : `${entry.items.length} de ${plural(allItems, "item", "itens")}`;
    return (
      <div key={`inv-${entry.invoiceId}`}>
        <div className="flex items-center gap-3 border-t border-theme-border py-3 pl-5 pr-5 transition-colors hover:bg-theme-raised">
          <button
            onClick={() => toggleInvoice(entry.invoiceId)}
            aria-expanded={expanded}
            className={`flex min-w-0 flex-1 items-center gap-3 text-left ${previsto ? "opacity-60" : ""}`}
          >
            <span aria-hidden="true" className="grid h-9 w-9 shrink-0 place-items-center rounded-full bg-rose-500/15 text-base">
              💳
            </span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-medium text-theme-1">{entry.name}</span>
              <span className="flex items-center gap-1.5 text-[11px] text-theme-4">
                {countLabel} · {expanded ? "clique para recolher" : "clique para ver"}
                {previsto && <span className="rounded-full bg-violet-500/15 px-1.5 py-px text-[10px] font-semibold text-violet-300">previsto</span>}
              </span>
            </span>
            <span className="shrink-0 whitespace-nowrap font-mono text-sm font-semibold text-rose-400">− {fmt(total)}</span>
            <span aria-hidden="true" className={`shrink-0 text-theme-4 transition-transform ${expanded ? "rotate-90" : ""}`}>
              ›
            </span>
          </button>
          <button
            onClick={() => setViewInvoiceId(entry.invoiceId)}
            className="grid h-8 w-8 shrink-0 place-items-center rounded-lg border border-theme-border text-theme-4 hover:border-violet-400 hover:text-theme-1"
            title="Ver/editar a fatura"
            aria-label={`Editar ${entry.name}`}
          >
            ✎
          </button>
        </div>
        {expanded && entry.items.map((t) => renderTxRow(t, true))}
      </div>
    );
  }

  // ---------- tela ----------

  return (
    <div>
      <header className="mb-6 flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold text-theme-1">Movimentações</h1>
          <p className="mt-1 text-sm text-theme-3">Acompanhe todas as suas movimentações financeiras.</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button onClick={handleImport} disabled={importing} className={headerBtn}>
            Importar CSV
          </button>
          <button onClick={handleExport} disabled={exporting} className={headerBtn} title="Exporta todos os lançamentos do período selecionado">
            Exportar CSV
          </button>
          <button
            onClick={() => setModal({ kind: "in", editing: null })}
            className="rounded-lg border border-violet-400/35 bg-theme-surface px-4 py-2 text-sm font-semibold text-theme-1 hover:bg-gradient-to-br hover:from-violet-700 hover:to-violet-300 hover:text-theme-bg"
          >
            + Entrada
          </button>
          <button
            onClick={() => setModal({ kind: "out", editing: null })}
            className="rounded-lg border border-rose-400/35 bg-theme-surface px-4 py-2 text-sm font-semibold text-theme-1 hover:bg-gradient-to-br hover:from-rose-600 hover:to-rose-400 hover:text-theme-bg"
          >
            + Saída
          </button>
        </div>
      </header>

      {/* KPIs: período inteiro, só o que já aconteceu (data ≤ hoje); previstos numa linha à parte */}
      <section className="mb-6 grid grid-cols-1 gap-4 md:grid-cols-3">
        <KpiCard icon="↓" iconClass="bg-emerald-500/15 text-emerald-400" label="Entradas" value={fmt(stats.inSum)}>
          <span className="text-emerald-400">{plural(stats.inCount, "lançamento")}</span>
          {stats.inPrev > 0 && <span className="text-theme-4"> · + {fmt(stats.inPrev)} previsto</span>}
        </KpiCard>
        <KpiCard icon="↑" iconClass="bg-rose-500/15 text-rose-400" label="Saídas" value={fmt(stats.outSum)}>
          <span className="text-rose-400">{plural(stats.outCount, "lançamento")}</span>
          {stats.outPrev > 0 && <span className="text-theme-4"> · + {fmt(stats.outPrev)} previsto</span>}
        </KpiCard>
        <KpiCard icon="⚖" iconClass="bg-violet-500/15 text-violet-300" label="Saldo do período" value={fmtSigned(saldo)}>
          <span className="text-violet-300">entradas − saídas</span>
          {(stats.inPrev > 0 || stats.outPrev > 0) && (
            <span className="text-theme-4"> · {fmtSigned(saldo + stats.inPrev - stats.outPrev)} com previstos</span>
          )}
        </KpiCard>
      </section>

      <div className="mb-5 flex flex-wrap items-center gap-3">
        <div className="flex rounded-full border border-theme-border bg-theme-surface p-1" role="tablist">
          {(
            [
              ["todas", "Todas"],
              ["in", "Entradas"],
              ["out", "Saídas"],
            ] as const
          ).map(([value, label]) => (
            <button
              key={value}
              role="tab"
              aria-selected={tab === value}
              onClick={() => setTab(value)}
              className={`rounded-full px-5 py-1.5 text-sm transition-colors ${
                tab === value ? "bg-gradient-to-br from-violet-700 to-violet-400 font-semibold text-theme-bg" : "text-theme-3 hover:text-theme-1"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
        <div className="flex-1" />
        <input
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="🔍 Buscar lançamento"
          aria-label="Buscar lançamento"
          className={`${fieldClass} w-52`}
        />
        <TagFilterPopover
          tags={availableTags}
          selectedIds={filterTagIds}
          noTag={filterNoTag}
          onToggleTag={toggleFilterTag}
          onToggleNoTag={() => setFilterNoTag((v) => !v)}
          onClear={clearTagFilter}
        />
        <select
          value={periodChoice}
          onChange={(e) => setPeriodChoice(e.target.value as PeriodChoice)}
          aria-label="Período"
          className={fieldClass}
        >
          <option value="current">{currentMonthLabel(now)}</option>
          {ROLLING_DAYS.map((d) => (
            <option key={d} value={String(d)}>
              {d} dias
            </option>
          ))}
          <option value="custom">Escolher mês/ano…</option>
        </select>
        {periodChoice === "custom" && (
          <>
            <select value={customYear} onChange={(e) => setCustomYear(Number(e.target.value))} aria-label="Ano" className={fieldClass}>
              {years.map((y) => (
                <option key={y} value={y}>
                  {y}
                </option>
              ))}
            </select>
            <select
              value={customMonth ?? "todos"}
              onChange={(e) => setCustomMonth(e.target.value === "todos" ? null : Number(e.target.value))}
              aria-label="Mês"
              className={fieldClass}
            >
              <option value="todos">Ano todo</option>
              {MONTH_NAMES.map((name, i) => (
                <option key={i} value={i + 1}>
                  {name}
                </option>
              ))}
            </select>
          </>
        )}
      </div>

      <div className="grid grid-cols-1 items-start gap-5 min-[900px]:grid-cols-[minmax(0,1.5fr)_minmax(300px,1fr)]">
        <section className="min-w-0 rounded-2xl border border-theme-border bg-theme-surface pb-1">
          <div className="flex flex-wrap items-center justify-between gap-2 px-5 pb-3 pt-5">
            <h2 className="text-base font-semibold text-theme-1">Últimas movimentações</h2>
            <span className="text-xs text-theme-4">{plural(filtered.length, "lançamento")}</span>
          </div>
          {loading && <div className="border-t border-theme-border py-10 text-center text-sm text-theme-4">Carregando...</div>}
          {!loading && filtered.length === 0 && (
            <div className="border-t border-theme-border px-5 py-12 text-center text-sm text-theme-4">
              {transactions.length === 0 ? "Nenhum lançamento no período." : "Nenhum lançamento encontrado com esses filtros."}
            </div>
          )}
          {!loading && filtered.length > 0 && (
            <div role="list">
              {days.map((day) => (
                <div key={day.date}>
                  <div className="flex justify-between border-t border-theme-border bg-theme-bg/60 px-5 py-2 font-mono text-[11px] uppercase tracking-wide text-theme-4">
                    <span>{dayLabel(day.date, now)}</span>
                    <span>
                      {day.net < 0 ? "−" : "+"} {fmt(Math.abs(day.net))}
                    </span>
                  </div>
                  {day.entries.map((entry) => (entry.kind === "tx" ? renderTxRow(entry.t) : renderInvoiceRow(entry)))}
                </div>
              ))}
            </div>
          )}
        </section>

        <aside className="grid min-w-0 gap-5">
          <section className="rounded-2xl border border-theme-border bg-theme-surface p-5">
            <div className="mb-4 flex items-center justify-between gap-2">
              <h2 className="text-base font-semibold text-theme-1">Saídas por tag</h2>
              {tagFilterCount > 0 && (
                <button onClick={clearTagFilter} className="text-xs text-theme-4 underline hover:text-violet-300">
                  limpar filtro
                </button>
              )}
            </div>
            <TagPieChart
              data={stats.chart.map((c) => c.amount)}
              total={stats.outSum}
              emptyText="Sem saídas no período."
              onToggle={(i) => {
                const key = stats.chart[i].key;
                if (key === "none") setFilterNoTag((v) => !v);
                else toggleFilterTag(key);
              }}
              isSelected={(i) => {
                const key = stats.chart[i].key;
                return key === "none" ? filterNoTag : filterTagIds.includes(key);
              }}
            />
          </section>

          <section className="rounded-2xl border border-theme-border bg-theme-surface p-5">
            <h2 className="mb-2 text-base font-semibold text-theme-1">Resumo do período</h2>
            <div className="flex flex-col text-sm">
              <SummaryRow label="Maior gasto">
                {stats.biggestOut ? (
                  <span className="truncate" title={stats.biggestOut.name}>
                    {stats.biggestOut.name} · {fmt(stats.biggestOut.amount)}
                  </span>
                ) : (
                  "—"
                )}
              </SummaryRow>
              <SummaryRow label="Maior categoria">
                {topCategory ? `${topCategory.amount.icon ? `${topCategory.amount.icon} ` : ""}${topCategory.amount.label}` : "—"}
              </SummaryRow>
              <SummaryRow label="Gasto sobre entradas">{stats.inSum > 0 ? `${Math.round((stats.outSum / stats.inSum) * 100)}%` : "—"}</SummaryRow>
              <SummaryRow label="Sem tag">
                {stats.untagged > 0 ? (
                  <button
                    onClick={() => setFilterNoTag((v) => !v)}
                    className="text-amber-400 underline decoration-dotted hover:text-amber-300"
                    title={filterNoTag ? "Tirar do filtro" : "Mostrar só os lançamentos sem tag"}
                  >
                    {plural(stats.untagged, "lançamento")}
                  </button>
                ) : (
                  <span className="text-theme-4">nenhum</span>
                )}
              </SummaryRow>
            </div>
            <p className="mt-3 text-[11px] text-theme-4">Valores do período até hoje; lançamentos previstos (datas futuras) ficam de fora, exceto em "Sem tag".</p>
          </section>
        </aside>
      </div>

      <TransactionModal
        open={!!modal}
        kind={modal?.kind ?? "in"}
        editing={modal?.editing ?? null}
        profileId={profile?.id ?? 0}
        defaultDate={today}
        availableTags={availableTags}
        onClose={() => setModal(null)}
        onCreate={handleCreate}
        onCreateInstallments={handleCreateInstallments}
        onUpdate={handleUpdate}
        onRenameGroup={handleRenameGroup}
        onCreateTag={handleCreateTag}
        onInvoiceSaved={reloadSilently}
        onDelete={(t) => {
          setModal(null);
          setDeletingTx(t);
        }}
        onViewGroup={(t) => {
          setModal(null);
          setViewGroupId(t.installmentGroupId);
        }}
      />

      <InvoiceModal
        invoiceId={viewInvoiceId}
        availableTags={availableTags}
        onCreateTag={handleCreateTag}
        onClose={() => setViewInvoiceId(null)}
        onChanged={reloadSilently}
      />

      <InstallmentGroupModal
        groupId={viewGroupId}
        onClose={() => setViewGroupId(null)}
        onDeleteRow={async (id) => {
          await api.transactions.delete(id);
          await reloadSilently();
        }}
        onDeleteGroup={async (groupId) => {
          await api.transactions.deleteInstallmentGroup(groupId);
          await reloadSilently();
        }}
      />

      <DeleteTransactionModal
        transaction={deletingTx}
        onDeleteSingle={deleteSingle}
        onDeleteGroup={deleteWholeGroup}
        onCancel={() => setDeletingTx(null)}
      />
    </div>
  );
}

function KpiCard({ icon, iconClass, label, value, children }: { icon: string; iconClass: string; label: string; value: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-4 rounded-2xl border border-theme-border bg-theme-surface p-5">
      <span aria-hidden="true" className={`grid h-12 w-12 shrink-0 place-items-center rounded-full text-xl font-bold ${iconClass}`}>
        {icon}
      </span>
      <div className="min-w-0">
        <div className="text-xs text-theme-3">{label}</div>
        <div className="my-0.5 font-mono text-2xl font-bold text-theme-1">{value}</div>
        <div className="text-xs font-semibold">{children}</div>
      </div>
    </div>
  );
}

function SummaryRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-3 border-t border-theme-border py-2 first:border-t-0">
      <span className="shrink-0 text-theme-3">{label}</span>
      <b className="min-w-0 truncate text-right font-semibold text-theme-1">{children}</b>
    </div>
  );
}
