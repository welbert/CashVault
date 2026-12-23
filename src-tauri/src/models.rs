use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSummary {
    pub id: i64,
    pub name: String,
    pub base_balance: f64,
    pub has_password: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TagRef {
    pub id: i64,
    pub name: String,
    pub icon: Option<String>,
    /// Chave da paleta (db::TAG_COLORS), não um hex.
    pub color: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagWithUsage {
    pub id: i64,
    pub name: String,
    pub icon: Option<String>,
    /// Chave da paleta (db::TAG_COLORS), não um hex.
    pub color: String,
    pub usage_count: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: i64,
    pub user_id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub date: String,
    pub amount: f64,
    pub installment_group_id: Option<i64>,
    pub installment_index: Option<i64>,
    pub installment_count: Option<i64>,
    /// Fatura à qual o lançamento pertence (item de fatura) — None para lançamentos comuns.
    pub invoice_id: Option<i64>,
    pub invoice_name: Option<String>,
    /// Rótulo "k/n" do item de fatura (só exibição; não gera lançamentos futuros).
    pub invoice_installment_index: Option<i64>,
    pub invoice_installment_count: Option<i64>,
    pub is_fixed: bool,
    /// Conta fixa paga por este lançamento (`pay_bill`) — None para lançamentos comuns.
    pub bill_id: Option<i64>,
    /// Entrada marcada com a tag da regra de rendimento ativa (`yield_settings`): conta
    /// como o "lançado" do mês, então o tipo não pode ser trocado.
    pub is_yield_launch: bool,
    /// Tem a tag da regra de rendimento ativa, em qualquer tipo (inclui `is_yield_launch`):
    /// o tipo não pode ser trocado — uma saída com a tag viraria um segundo "lançado".
    pub has_yield_tag: bool,
    pub tags: Vec<TagRef>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
}

/// Item de fatura como chega do frontend (criar/editar fatura).
#[derive(serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceItemInput {
    pub name: String,
    pub amount: f64,
    #[serde(default)]
    pub tag_ids: Vec<i64>,
    #[serde(default, deserialize_with = "de_parcela_part")]
    pub installment_index: Option<i64>,
    #[serde(default, deserialize_with = "de_parcela_part")]
    pub installment_count: Option<i64>,
    #[serde(default)]
    pub is_fixed: bool,
}

/// Lê um lado do "k/n" aceitando qualquer número JSON: fora do intervalo de i64 ou
/// fracionário vira 0, que o `validate_invoice` rejeita com a mensagem de parcela
/// inválida — em vez de a desserialização do comando falhar com um erro cru do serde.
fn de_parcela_part<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw: Option<f64> = serde::Deserialize::deserialize(deserializer)?;
    Ok(raw.map(|v| if v.is_finite() && v.fract() == 0.0 && v.abs() <= 1e15 { v as i64 } else { 0 }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceItem {
    pub transaction_id: i64,
    pub name: String,
    pub amount: f64,
    pub tags: Vec<TagRef>,
    pub installment_index: Option<i64>,
    pub installment_count: Option<i64>,
    pub is_fixed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invoice {
    pub id: i64,
    pub user_id: i64,
    pub card_id: i64,
    pub name: String,
    pub date: String,
    pub total: f64,
    pub items: Vec<InvoiceItem>,
}

/// Item sugerido pra próxima fatura (ver `commands::invoices::next_invoice_items`).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedInvoiceItem {
    pub name: String,
    pub amount: f64,
    pub tags: Vec<TagRef>,
    pub installment_index: Option<i64>,
    pub installment_count: Option<i64>,
    pub is_fixed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceSuggestion {
    pub source_invoice_id: i64,
    pub source_name: String,
    pub source_date: String,
    pub items: Vec<SuggestedInvoiceItem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceDraft {
    pub card_id: i64,
    /// JSON opaco pro backend — formato em src/lib/invoice.ts (InvoiceDraftPayload).
    pub payload: String,
    pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BillStatus {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub frequency: String,
    pub due_month: Option<i64>,
    pub estimated_value: f64,
    pub paid: bool,
    pub paid_amount: Option<f64>,
    pub paid_transaction_id: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: i64,
    pub user_id: i64,
    pub kind: String,
    pub name: String,
    /// Emoji escolhido; `None` = ícone padrão do tipo (🎯 meta / 🛒 compra, no frontend).
    pub icon: Option<String>,
    pub target_value: f64,
    /// Saldo total atual do perfil (`db::current_saldo`) — cada item é comparado com ele inteiro.
    pub current_saldo: f64,
    /// Parte do valor que o saldo cobre: `clamp(saldo, 0, target_value)`. Compra concluída = 0.
    pub covered: f64,
    /// `covered / target_value` em % (0..100). Compra concluída = 100.
    pub pct: f64,
    /// Quanto falta: `max(target_value − saldo, 0)` — o "− falta" e a base da previsão do item.
    pub missing: f64,
    /// Quanto sobra: `max(saldo − target_value, 0)` — o "+ sobra".
    pub surplus: f64,
    pub is_primary: bool,
    /// Compra marcada como concluída (`datetime('now')`, UTC); fica fora da linha de totais e da principal.
    pub completed_at: Option<String>,
}

/// Linha "Todos os objetivos juntos" de Metas & Compras: soma dos itens ativos (metas +
/// compras não concluídas) contra o saldo inteiro (`get_targets_overview`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetsOverview {
    /// Quantos itens ativos entraram na soma.
    pub count: i64,
    pub total_value: f64,
    pub saldo: f64,
    /// `clamp(saldo, 0, total_value) / total_value` em % (0 sem itens).
    pub pct: f64,
    /// `max(total_value − saldo, 0)`.
    pub missing: f64,
    /// `max(saldo − total_value, 0)`.
    pub surplus: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthSummary {
    pub year: i64,
    pub month: i64,
    pub in_total: f64,
    pub out_total: f64,
    pub lucro: f64,
}

/// Médias dos últimos 12 meses fechados (ver `db::monthly_average`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyAverage {
    /// Quantos meses (com pelo menos uma transação) entraram na média — 0 = sem dados.
    pub months_count: i64,
    pub avg_out: f64,
    pub avg_lucro: f64,
    /// Saldo total atual do perfil (`db::current_saldo`, mesma base da meta/compra) —
    /// usado em "o caixa cobre ~N meses", independente do mês selecionado.
    pub current_saldo: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaldoPoint {
    pub month: i64,
    pub saldo: f64,
    pub pct_change: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagAmount {
    pub label: String,
    /// Ícone/cor da tag — `None` nos buckets "Sem tag" e "Outros" (cor neutra no gráfico).
    pub icon: Option<String>,
    pub color: Option<String>,
    pub total: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardData {
    pub month_totals: MonthSummary,
    pub month_history: Vec<MonthSummary>,
    pub saldo_atual: f64,
    pub saldo_history: Vec<SaldoPoint>,
    pub year_series: Vec<MonthSummary>,
    pub year_balance_up_to_month: f64,
    pub years_with_data: Vec<i64>,
    pub months_with_data: Vec<i64>,
    pub in_by_tag: Vec<TagAmount>,
    pub out_by_tag: Vec<TagAmount>,
    pub monthly_average: MonthlyAverage,
}

#[derive(Serialize, serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DashboardLayoutItem {
    pub card_key: String,
    pub x: i64,
    pub y: i64,
    pub size: String,
    pub visible: bool,
}

/// Regra de rendimento do caixa do perfil (`yield_settings`) — genérica, os valores
/// são configuração do usuário. Sem linha na tabela = defaults (desativado, 100%, 30 dias, retroativo).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YieldSettings {
    pub enabled: bool,
    pub cdi_pct: f64,
    pub grace_days: i64,
    pub retroactive: bool,
    pub tag_id: Option<i64>,
}

/// Entrada com a tag de rendimento que marca o mês como "lançado".
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YieldLaunch {
    pub transaction_id: i64,
    pub name: String,
    pub date: String,
    pub amount: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YieldMonthStatus {
    pub year: i64,
    pub month: i64,
    /// Último dia do mês (`YYYY-MM-DD`) — data da entrada ao confirmar.
    pub last_day: String,
    /// Rendimento reconhecido dentro do mês até `as_of` (o que é confirmado).
    pub recognized: f64,
    /// Rendimento ainda em carência em `as_of` (pode se perder). Só no mês corrente.
    pub pending: f64,
    /// Algum dia usou taxa estimada (não publicada ainda / sem rede).
    pub estimated: bool,
    pub as_of: String,
    /// Confirmar/Ajustar liberados (mês corrente: só no último dia; mês anterior: sempre).
    pub can_confirm: bool,
    pub launched: Option<YieldLaunch>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YieldStatus {
    /// false = regra desativada ou sem tag (card fica como sempre foi).
    pub active: bool,
    pub tag_id: Option<i64>,
    /// false = nenhuma taxa CDI no cache (primeiro uso sem rede).
    pub rates_available: bool,
    /// A busca da taxa nesta chamada falhou (usou só o cache).
    pub fetch_failed: bool,
    pub current: Option<YieldMonthStatus>,
    /// Mês anterior, só quando ainda não lançado e com rendimento > 0.
    pub previous: Option<YieldMonthStatus>,
}
