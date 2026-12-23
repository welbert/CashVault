import { invoke } from "@tauri-apps/api/core";
import { logger } from "../logger";
import { TagColor } from "./tagColors";

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    logger.error(`invoke ${command} falhou`, err);
    throw err;
  }
}

export type UserSummary = {
  id: number;
  name: string;
  baseBalance: number;
  hasPassword: boolean;
};

export type TransactionKind = "in" | "out";

export type TagRef = {
  id: number;
  name: string;
  /** Emoji da tag (null = ícone padrão, DEFAULT_TAG_ICON). */
  icon: string | null;
  /** Chave da paleta (TagColor em lib/tagColors.ts), nunca um hex. */
  color: string;
};

export type TagWithUsage = TagRef & {
  usageCount: number;
};

export type Transaction = {
  id: number;
  userId: number;
  type: TransactionKind;
  name: string;
  date: string;
  amount: number;
  installmentGroupId: number | null;
  installmentIndex: number | null;
  installmentCount: number | null;
  /** Fatura à qual o lançamento pertence — item de fatura não se edita/remove sozinho, só pela fatura. */
  invoiceId: number | null;
  invoiceName: string | null;
  /** Rótulo "k/n" do item de fatura (só exibição; não é o parcelamento de installment*). */
  invoiceInstallmentIndex: number | null;
  invoiceInstallmentCount: number | null;
  isFixed: boolean;
  /** Conta fixa paga por este lançamento (`pay_bill`) — tipo não pode ser trocado. */
  billId: number | null;
  /** Entrada de rendimento do caixa (tag da regra ativa) — tipo não pode ser trocado. */
  isYieldLaunch: boolean;
  /** Tem a tag da regra de rendimento ativa, em qualquer tipo (inclui `isYieldLaunch`) — tipo não pode ser trocado. */
  hasYieldTag: boolean;
  tags: TagRef[];
};

export type Card = {
  id: number;
  userId: number;
  name: string;
};

export type InvoiceItemInput = {
  name: string;
  amount: number;
  tagIds: number[];
  installmentIndex: number | null;
  installmentCount: number | null;
  isFixed: boolean;
};

export type InvoiceItem = {
  transactionId: number;
  name: string;
  amount: number;
  tags: TagRef[];
  installmentIndex: number | null;
  installmentCount: number | null;
  isFixed: boolean;
};

export type Invoice = {
  id: number;
  userId: number;
  cardId: number;
  name: string;
  date: string;
  total: number;
  items: InvoiceItem[];
};

export type SuggestedInvoiceItem = Omit<InvoiceItem, "transactionId">;

export type InvoiceSuggestion = {
  sourceInvoiceId: number;
  sourceName: string;
  sourceDate: string;
  items: SuggestedInvoiceItem[];
};

export type InvoiceDraft = {
  cardId: number;
  /** JSON de InvoiceDraftPayload (src/lib/invoice.ts). */
  payload: string;
  updatedAt: string;
};

export type InvoiceInput = {
  name: string;
  date: string;
  total: number;
  items: InvoiceItemInput[];
};

export type BillFrequency = "monthly" | "yearly";

export type BillStatus = {
  id: number;
  userId: number;
  name: string;
  frequency: BillFrequency;
  dueMonth: number | null;
  estimatedValue: number;
  paid: boolean;
  paidAmount: number | null;
  paidTransactionId: number | null;
};

export type TargetKind = "goal" | "purchase";

/**
 * Meta/compra com a alocação por prioridade já calculada no backend (`commands/targets.rs`):
 * metas e compras dividem o saldo numa fila única; cada item ativo recebe o que sobrou
 * dos da frente, até o seu valor.
 */
export type Target = {
  id: number;
  userId: number;
  kind: TargetKind;
  name: string;
  /** null = ícone padrão do tipo (`defaultTargetIcon`). */
  icon: string | null;
  targetValue: number;
  /** Saldo total atual do perfil (a base que a fila divide). */
  currentSaldo: number;
  /** Posição na fila (menor = antes); não é contígua. */
  priority: number;
  /** Parte do saldo reservada para este item (0..targetValue). */
  allocated: number;
  /** allocated / targetValue em % (0..100); compra concluída = 100. */
  pct: number;
  /** targetValue − allocated (≥ 0). */
  missing: number;
  /** Sobra do saldo depois da fila inteira — só no último item ativo, 0 nos demais. */
  surplus: number;
  /** surplus se nada falta, senão −missing. */
  remaining: number;
  /** Soma dos itens ativos até este (inclusive) − saldo; ≤ 0 = coberto. Base da previsão. */
  cumulativeNeeded: number;
  isPrimary: boolean;
  /** Compra concluída (fora da fila); null = ativa. Metas nunca são concluídas. */
  completedAt: string | null;
};

export type MonthSummary = {
  year: number;
  month: number;
  inTotal: number;
  outTotal: number;
  lucro: number;
};

/** Médias dos últimos 12 meses fechados (mês corrente real e futuros excluídos; só meses com transação). */
export type MonthlyAverage = {
  /** 0 = nenhum mês com dados na janela. */
  monthsCount: number;
  avgOut: number;
  avgLucro: number;
  /** Saldo total atual do perfil (mesma base da meta/compra), independente do mês selecionado. */
  currentSaldo: number;
};

export type SaldoPoint = {
  month: number;
  saldo: number;
  pctChange: number | null;
};

export type TagAmount = {
  label: string;
  /** null nos buckets "Sem tag" e "Outros". */
  icon: string | null;
  color: string | null;
  total: number;
};

export type DashboardData = {
  monthTotals: MonthSummary;
  monthHistory: MonthSummary[];
  saldoAtual: number;
  saldoHistory: SaldoPoint[];
  yearSeries: MonthSummary[];
  yearBalanceUpToMonth: number;
  yearsWithData: number[];
  monthsWithData: number[];
  inByTag: TagAmount[];
  outByTag: TagAmount[];
  monthlyAverage: MonthlyAverage;
};

/** Largura (1º número, em colunas de GRID_COLS = 6) x altura (2º número, em linhas de ROW_HEIGHT) — ver SIZE_DIMENSIONS em dashboard-cards/catalog.ts. */
export type CardSize =
  | "1x1" | "1x2" | "1x3"
  | "2x1" | "2x2" | "2x3"
  | "3x1" | "3x2" | "3x3"
  | "4x1" | "4x2" | "4x3"
  | "5x1" | "5x2" | "5x3"
  | "6x1" | "6x2" | "6x3";

export type DashboardLayoutItem = {
  cardKey: string;
  x: number;
  y: number;
  size: CardSize;
  visible: boolean;
};

export type ImportResult = {
  imported: number;
  errors: string[];
};

/** Regra de rendimento do caixa do perfil (genérica — os valores são configuração do usuário). */
export type YieldSettings = {
  enabled: boolean;
  /** % do CDI (100 = 100% do CDI). */
  cdiPct: number;
  /** Carência por depósito, em dias corridos (0 = sem carência). */
  graceDays: number;
  /** Pendente da carência creditado no vencimento (true) ou descartado (false). */
  retroactive: boolean;
  /** Tag da entrada de rendimento — sem tag a regra fica inativa. */
  tagId: number | null;
};

export type YieldLaunch = {
  transactionId: number;
  name: string;
  date: string;
  amount: number;
};

export type YieldMonthStatus = {
  year: number;
  month: number;
  /** Último dia do mês (YYYY-MM-DD) — data da entrada ao confirmar. */
  lastDay: string;
  /** Rendimento reconhecido no mês até `asOf` — o valor que é confirmado. */
  recognized: number;
  /** Ainda em carência em `asOf` (pode se perder). Só no mês corrente. */
  pending: number;
  estimated: boolean;
  asOf: string;
  /** Mês corrente: só no último dia do mês. Mês anterior: sempre. */
  canConfirm: boolean;
  launched: YieldLaunch | null;
};

export type YieldStatus = {
  active: boolean;
  tagId: number | null;
  ratesAvailable: boolean;
  fetchFailed: boolean;
  /** Mês corrente REAL (não o selecionado no Dashboard). */
  current: YieldMonthStatus | null;
  /**
   * Mês anterior, só se ainda não lançado nem dispensado e com rendimento > 0 — ou,
   * sem nenhuma taxa CDI (recognized = 0), se havia saldo: aí só dá pra lançar à mão.
   */
  previous: YieldMonthStatus | null;
};

export type TransactionListParams = {
  userId: number;
  year?: number;
  month?: number;
  startDate?: string;
  endDate?: string;
  tagIds?: number[];
};

export const api = {
  users: {
    list: () => call<UserSummary[]>("list_users"),
    create: (name: string, baseBalance?: number) => call<number>("create_user", { name, baseBalance }),
    getActive: () => call<UserSummary | null>("get_active_profile"),
    switchActive: (userId: number) => call<void>("switch_active_profile", { userId }),
    rename: (userId: number, name: string) => call<void>("rename_user", { userId, name }),
    updateBaseBalance: (userId: number, baseBalance: number) =>
      call<void>("update_user_base_balance", { userId, baseBalance }),
    delete: (userId: number) => call<void>("delete_user", { userId }),
  },
  transactions: {
    list: (params: TransactionListParams) => call<Transaction[]>("list_transactions", params),
    create: (params: { userId: number; kind: TransactionKind; name: string; date: string; amount: number; tagIds?: number[] }) =>
      call<number>("create_transaction", params),
    createInstallmentPurchase: (params: {
      userId: number;
      name: string;
      firstDate: string;
      totalAmount: number;
      installmentCount: number;
      tagIds?: number[];
    }) => call<number[]>("create_installment_purchase", params),
    /** `kind` troca entrada ↔ saída (rejeitado pra parcelado/fatura/conta/rendimento — ver `typeLockReason`); omitido mantém o tipo. */
    update: (params: { id: number; kind?: TransactionKind; name: string; date: string; amount: number; tagIds?: number[] }) =>
      call<void>("update_transaction", params),
    /** Troca só as tags de um lançamento (item de fatura é rejeitado). */
    setTags: (id: number, tagIds: number[]) => call<void>("set_transaction_tags", { id, tagIds }),
    delete: (id: number) => call<void>("delete_transaction", { id }),
    deleteInstallmentGroup: (groupId: number) => call<number>("delete_installment_group", { groupId }),
    renameInstallmentGroup: (groupId: number, name: string) =>
      call<void>("update_installment_group_name", { groupId, name }),
    listInstallmentGroup: (groupId: number) => call<Transaction[]>("list_installment_group", { groupId }),
    yearsWithData: (userId: number) => call<number[]>("get_years_with_data", { userId }),
    monthsWithData: (userId: number, year: number) => call<number[]>("get_months_with_data", { userId, year }),
  },
  cards: {
    /** Cartão padrão do perfil (criado se faltar). Sem UI de cartões ainda — a fatura usa sempre este. */
    getDefault: (userId: number) => call<Card>("get_default_card", { userId }),
  },
  invoices: {
    create: (cardId: number, input: InvoiceInput) => call<number>("create_invoice", { cardId, ...input }),
    update: (id: number, input: InvoiceInput) => call<void>("update_invoice", { id, ...input }),
    delete: (id: number) => call<void>("delete_invoice", { id }),
    get: (id: number) => call<Invoice>("get_invoice", { id }),
    suggest: (cardId: number) => call<InvoiceSuggestion | null>("suggest_invoice_items", { cardId }),
    getDraft: (cardId: number) => call<InvoiceDraft | null>("get_invoice_draft", { cardId }),
    saveDraft: (cardId: number, payload: string) => call<void>("save_invoice_draft", { cardId, payload }),
    deleteDraft: (cardId: number) => call<void>("delete_invoice_draft", { cardId }),
  },
  targets: {
    list: (userId: number, kind?: TargetKind) => call<Target[]>("list_targets", { userId, kind }),
    create: (params: { userId: number; kind: TargetKind; name: string; targetValue: number; icon: string | null }) =>
      call<number>("create_target", params),
    update: (params: { id: number; name: string; targetValue: number; icon: string | null }) => call<void>("update_target", params),
    delete: (id: number) => call<void>("delete_target", { id }),
    setPrimary: (id: number) => call<void>("set_primary_target", { id }),
    /** Concluir só marca (não cria lançamento) e tira da fila/da principal; reabrir volta pro fim da fila. */
    setCompleted: (id: number, completed: boolean) => call<void>("set_target_completed", { id, completed }),
    /** `orderedIds` = todos os itens ativos (metas + compras não concluídas) do perfil, na nova ordem. */
    reorder: (userId: number, orderedIds: number[]) => call<void>("reorder_targets", { userId, orderedIds }),
  },
  tags: {
    list: (userId: number) => call<TagWithUsage[]>("list_tags", { userId }),
    /** Sem `appearance` (criação rápida na busca de tags) a tag nasce sem ícone e com a cor padrão. */
    create: (userId: number, name: string, appearance?: { icon: string | null; color: TagColor }) =>
      call<number>("create_tag", { userId, name, icon: appearance?.icon ?? null, color: appearance?.color ?? null }),
    update: (id: number, data: { name: string; icon: string | null; color: TagColor }) => call<void>("update_tag", { id, ...data }),
    delete: (id: number) => call<void>("delete_tag", { id }),
  },
  bills: {
    list: (userId: number, year: number, month: number) => call<BillStatus[]>("list_bills", { userId, year, month }),
    create: (params: { userId: number; name: string; frequency: BillFrequency; dueMonth?: number; estimatedValue: number }) =>
      call<number>("create_bill", params),
    update: (params: { id: number; name: string; frequency: BillFrequency; dueMonth?: number; estimatedValue: number }) =>
      call<void>("update_bill", params),
    delete: (id: number) => call<void>("delete_bill", { id }),
    pay: (params: { userId: number; billId: number; year: number; month?: number; amount: number; date: string }) =>
      call<number>("pay_bill", params),
  },
  reports: {
    getDashboard: (userId: number, year: number, month: number) =>
      call<DashboardData>("get_dashboard", { userId, year, month }),
    /** Só a média mensal (mesma de `DashboardData.monthlyAverage`). */
    getMonthlyAverage: (userId: number) => call<MonthlyAverage>("get_monthly_average", { userId }),
  },
  yields: {
    getSettings: (userId: number) => call<YieldSettings>("get_yield_settings", { userId }),
    saveSettings: (userId: number, settings: YieldSettings) => call<void>("save_yield_settings", { userId, ...settings }),
    /** Pode buscar a taxa CDI na internet (no backend, sem travar a UI); falha de rede não vira erro. */
    getStatus: (userId: number) => call<YieldStatus>("get_yield_status", { userId }),
    /** Lança o rendimento do mês (entrada com a tag da regra, no último dia); rejeita se o mês já foi lançado. */
    confirm: (userId: number, year: number, month: number, amount: number) =>
      call<number>("confirm_yield", { userId, year, month, amount }),
    /** "Dispensar" o mês anterior não lançado: o banner não volta. */
    dismissMonth: (userId: number, year: number, month: number) => call<void>("dismiss_yield_month", { userId, year, month }),
  },
  dashboardLayout: {
    get: (userId: number) => call<DashboardLayoutItem[]>("get_dashboard_layout", { userId }),
    save: (userId: number, items: DashboardLayoutItem[]) => call<void>("save_dashboard_layout", { userId, items }),
  },
  export: {
    transactionsCsv: (params: TransactionListParams & { path: string }) =>
      call<number>("export_transactions_csv", params),
  },
  import: {
    transactionsCsv: (params: { path: string; userId: number }) =>
      call<ImportResult>("import_transactions_csv", params),
  },
  logs: {
    open: () => call<void>("open_log_dir"),
  },
  backup: {
    getFolder: () => call<string | null>("get_backup_folder"),
    setFolder: (path: string) => call<void>("set_backup_folder", { path }),
    clearFolder: () => call<void>("clear_backup_folder"),
    run: () => call<void>("run_backup"),
    import: (path: string) => call<void>("import_backup", { path }),
  },
};
