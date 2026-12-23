//! Faturas de cartão de crédito. Uma fatura é um cabeçalho (`invoices`: nome, data
//! de pagamento, total) + N itens, e cada item é uma transação `out` real com
//! `transactions.invoice_id` apontando pra fatura e `date` = data de pagamento —
//! assim gráficos por tag, totais do mês e o CSV continuam funcionando sem mudança.
//!
//! Regras centrais (validadas aqui mesmo que o frontend já valide):
//! - soma dos itens == total, comparada em centavos inteiros;
//! - nenhum item vazio/zerado; parcela "k/n" opcional com 1 ≤ k ≤ n ≤ 999;
//! - os itens só são criados/trocados/removidos junto com a fatura inteira,
//!   numa única transação do banco.
//!
//! Sem UI de cartões ainda: o frontend usa o cartão padrão (`get_default_card`),
//! mas todos os comandos já recebem `card_id` pra um seletor futuro não exigir
//! mudança no backend.

use super::transactions::attach_tags;
use crate::db;
use crate::models::{Card, Invoice, InvoiceDraft, InvoiceItem, InvoiceItemInput, InvoiceSuggestion, SuggestedInvoiceItem, Transaction};
use crate::AppState;
use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use tauri::State;

/// Maior n aceito em "k/n" (mesmo limite do frontend, MAX_PARCELA_COUNT em src/lib/invoice.ts).
pub(crate) const MAX_INSTALLMENT_COUNT: i64 = 999;

pub(crate) fn to_cents(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

/// Valida cabeçalho + itens de uma fatura. Função pura (testada abaixo).
pub(crate) fn validate_invoice(name: &str, date: &str, total: f64, items: &[InvoiceItemInput]) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Nome da fatura não pode ser vazio".to_string());
    }
    NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| "Data de pagamento inválida".to_string())?;
    let total_cents = to_cents(total);
    if total_cents <= 0 {
        return Err("Valor total deve ser maior que zero".to_string());
    }
    if items.is_empty() {
        return Err("A fatura precisa de pelo menos um item".to_string());
    }
    let mut sum_cents: i64 = 0;
    for (i, item) in items.iter().enumerate() {
        let n = i + 1;
        if item.name.trim().is_empty() {
            return Err(format!("Item {n}: descrição não pode ser vazia"));
        }
        let cents = to_cents(item.amount);
        if cents <= 0 {
            return Err(format!("Item {n}: valor deve ser maior que zero"));
        }
        match (item.installment_index, item.installment_count) {
            (None, None) => {}
            (Some(k), Some(total)) if k >= 1 && k <= total && total <= MAX_INSTALLMENT_COUNT => {}
            _ => return Err(format!("Item {n}: parcela inválida (use k/n com 1 ≤ k ≤ n ≤ {MAX_INSTALLMENT_COUNT})")),
        }
        sum_cents += cents;
    }
    if sum_cents != total_cents {
        return Err(format!(
            "A soma dos itens (R$ {:.2}) não bate com o total da fatura (R$ {:.2})",
            sum_cents as f64 / 100.0,
            total_cents as f64 / 100.0
        ));
    }
    Ok(())
}

/// Regra de auto-preenchimento da próxima fatura a partir dos itens da última:
/// - parcela k/n com k < n → volta como (k+1)/n (fixo ou não);
/// - marcado Fixo → volta; se a parcela já tinha terminado (k ≥ n), volta sem rótulo
///   (o gasto fixo continua, a contagem de parcelas é que acabou);
/// - sem parcela e não fixo, ou parcela terminada e não fixo → não volta.
///
/// Descrição, valor, tags e is_fixed são copiados. Função pura (testada abaixo).
pub(crate) fn next_invoice_items(prev: &[SuggestedInvoiceItem]) -> Vec<SuggestedInvoiceItem> {
    prev.iter()
        .filter_map(|it| {
            match (it.installment_index, it.installment_count) {
                (Some(k), Some(n)) if k < n => Some(SuggestedInvoiceItem {
                    installment_index: Some(k + 1),
                    installment_count: Some(n),
                    ..it.clone()
                }),
                _ if it.is_fixed => Some(SuggestedInvoiceItem {
                    installment_index: None,
                    installment_count: None,
                    ..it.clone()
                }),
                _ => None,
            }
        })
        .collect()
}

fn card_owner(conn: &Connection, card_id: i64) -> Result<i64, String> {
    conn.query_row("SELECT user_id FROM cards WHERE id = ?1", params![card_id], |row| row.get(0))
        .map_err(|_| "Cartão não encontrado".to_string())
}

/// Insere os itens como transações `out` ligadas à fatura (dentro da transação do chamador).
fn insert_items(conn: &Connection, user_id: i64, invoice_id: i64, date: &str, items: &[InvoiceItemInput]) -> Result<(), String> {
    for item in items {
        conn.execute(
            "INSERT INTO transactions (user_id, type, name, date, amount, invoice_id, invoice_installment_index, invoice_installment_count, is_fixed)
             VALUES (?1, 'out', ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                user_id,
                item.name.trim(),
                date,
                to_cents(item.amount) as f64 / 100.0,
                invoice_id,
                item.installment_index,
                item.installment_count,
                item.is_fixed
            ],
        )
        .map_err(|e| e.to_string())?;
        let tx_id = conn.last_insert_rowid();
        for tag_id in &item.tag_ids {
            conn.execute(
                "INSERT OR IGNORE INTO transaction_tags (transaction_id, tag_id)
                 SELECT ?1, id FROM tags WHERE id = ?2 AND user_id = ?3",
                params![tx_id, tag_id, user_id],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Itens (transações) de uma fatura, com tags, em ordem de inserção.
fn load_invoice_transactions(conn: &Connection, invoice_id: i64) -> Result<Vec<Transaction>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, user_id, type, name, date, amount, invoice_installment_index, invoice_installment_count, is_fixed
             FROM transactions WHERE invoice_id = ?1 ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![invoice_id], |row| {
            Ok(Transaction {
                id: row.get(0)?,
                user_id: row.get(1)?,
                kind: row.get(2)?,
                name: row.get(3)?,
                date: row.get(4)?,
                amount: row.get(5)?,
                installment_group_id: None,
                installment_index: None,
                installment_count: None,
                invoice_id: Some(invoice_id),
                invoice_name: None,
                invoice_installment_index: row.get(6)?,
                invoice_installment_count: row.get(7)?,
                is_fixed: row.get(8)?,
                bill_id: None,
                is_yield_launch: false,
                has_yield_tag: false,
                tags: Vec::new(),
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    attach_tags(conn, rows)
}

#[tauri::command]
pub fn get_default_card(user_id: i64, state: State<AppState>) -> Result<Card, String> {
    let conn = state.db.lock().unwrap();
    let id = db::ensure_default_card(&conn, user_id)?;
    conn.query_row("SELECT id, user_id, name FROM cards WHERE id = ?1", params![id], |row| {
        Ok(Card { id: row.get(0)?, user_id: row.get(1)?, name: row.get(2)? })
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_invoice(
    card_id: i64,
    name: String,
    date: String,
    total: f64,
    items: Vec<InvoiceItemInput>,
    state: State<AppState>,
) -> Result<i64, String> {
    validate_invoice(&name, &date, total, &items)?;
    let mut conn = state.db.lock().unwrap();
    let user_id = card_owner(&conn, card_id)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO invoices (user_id, card_id, name, date, total) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![user_id, card_id, name.trim(), date, to_cents(total) as f64 / 100.0],
    )
    .map_err(|e| e.to_string())?;
    let invoice_id = tx.last_insert_rowid();
    insert_items(&tx, user_id, invoice_id, &date, &items)?;
    // registrar a fatura consome o rascunho do cartão
    tx.execute("DELETE FROM invoice_drafts WHERE card_id = ?1", params![card_id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(invoice_id)
}

/// Troca cabeçalho e TODOS os itens da fatura de uma vez (apaga os itens antigos e
/// recria), numa única transação do banco. O cartão da fatura não muda.
#[tauri::command]
pub fn update_invoice(
    id: i64,
    name: String,
    date: String,
    total: f64,
    items: Vec<InvoiceItemInput>,
    state: State<AppState>,
) -> Result<(), String> {
    validate_invoice(&name, &date, total, &items)?;
    let mut conn = state.db.lock().unwrap();
    let user_id: i64 = conn
        .query_row("SELECT user_id FROM invoices WHERE id = ?1", params![id], |row| row.get(0))
        .map_err(|_| "Fatura não encontrada".to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE invoices SET name = ?1, date = ?2, total = ?3, updated_at = datetime('now') WHERE id = ?4",
        params![name.trim(), date, to_cents(total) as f64 / 100.0, id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM transactions WHERE invoice_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    insert_items(&tx, user_id, id, &date, &items)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// Remove a fatura e todos os lançamentos dela.
#[tauri::command]
pub fn delete_invoice(id: i64, state: State<AppState>) -> Result<(), String> {
    let mut conn = state.db.lock().unwrap();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    // explícito, embora transactions.invoice_id já seja ON DELETE CASCADE
    tx.execute("DELETE FROM transactions WHERE invoice_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM invoices WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_invoice(id: i64, state: State<AppState>) -> Result<Invoice, String> {
    let conn = state.db.lock().unwrap();
    let (user_id, card_id, name, date, total): (i64, i64, String, String, f64) = conn
        .query_row(
            "SELECT user_id, card_id, name, date, total FROM invoices WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .map_err(|_| "Fatura não encontrada".to_string())?;
    let items = load_invoice_transactions(&conn, id)?
        .into_iter()
        .map(|t| InvoiceItem {
            transaction_id: t.id,
            name: t.name,
            amount: t.amount,
            tags: t.tags,
            installment_index: t.invoice_installment_index,
            installment_count: t.invoice_installment_count,
            is_fixed: t.is_fixed,
        })
        .collect();
    Ok(Invoice { id, user_id, card_id, name, date, total, items })
}

/// Sugestão de itens pra uma fatura nova do cartão, a partir da última fatura dele
/// (maior data, desempate pelo maior id) — regra em `next_invoice_items`.
/// `None` se o cartão ainda não tem fatura.
#[tauri::command]
pub fn suggest_invoice_items(card_id: i64, state: State<AppState>) -> Result<Option<InvoiceSuggestion>, String> {
    let conn = state.db.lock().unwrap();
    let last: Option<(i64, String, String)> = conn
        .query_row(
            "SELECT id, name, date FROM invoices WHERE card_id = ?1 ORDER BY date DESC, id DESC LIMIT 1",
            params![card_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((invoice_id, source_name, source_date)) = last else {
        return Ok(None);
    };
    let prev: Vec<SuggestedInvoiceItem> = load_invoice_transactions(&conn, invoice_id)?
        .into_iter()
        .map(|t| SuggestedInvoiceItem {
            name: t.name,
            amount: t.amount,
            tags: t.tags,
            installment_index: t.invoice_installment_index,
            installment_count: t.invoice_installment_count,
            is_fixed: t.is_fixed,
        })
        .collect();
    Ok(Some(InvoiceSuggestion {
        source_invoice_id: invoice_id,
        source_name,
        source_date,
        items: next_invoice_items(&prev),
    }))
}

#[tauri::command]
pub fn get_invoice_draft(card_id: i64, state: State<AppState>) -> Result<Option<InvoiceDraft>, String> {
    let conn = state.db.lock().unwrap();
    conn.query_row(
        "SELECT card_id, payload, updated_at FROM invoice_drafts WHERE card_id = ?1",
        params![card_id],
        |row| Ok(InvoiceDraft { card_id: row.get(0)?, payload: row.get(1)?, updated_at: row.get(2)? }),
    )
    .optional()
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_invoice_draft(card_id: i64, payload: String, state: State<AppState>) -> Result<(), String> {
    serde_json::from_str::<serde_json::Value>(&payload).map_err(|_| "Rascunho inválido".to_string())?;
    let conn = state.db.lock().unwrap();
    card_owner(&conn, card_id)?;
    conn.execute(
        "INSERT INTO invoice_drafts (card_id, payload, updated_at) VALUES (?1, ?2, datetime('now'))
         ON CONFLICT(card_id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
        params![card_id, payload],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_invoice_draft(card_id: i64, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    conn.execute("DELETE FROM invoice_drafts WHERE card_id = ?1", params![card_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TagRef;

    fn item(name: &str, amount: f64, parcela: Option<(i64, i64)>, is_fixed: bool) -> InvoiceItemInput {
        InvoiceItemInput {
            name: name.to_string(),
            amount,
            tag_ids: vec![],
            installment_index: parcela.map(|p| p.0),
            installment_count: parcela.map(|p| p.1),
            is_fixed,
        }
    }

    #[test]
    fn valid_invoice_passes() {
        let items = vec![item("Roupas", 350.0, None, false), item("Academia", 150.0, Some((2, 10)), true)];
        assert!(validate_invoice("Fatura", "2026-12-20", 500.0, &items).is_ok());
    }

    #[test]
    fn sum_is_compared_in_cents() {
        // 0.1 + 0.2 != 0.3 em f64, mas em centavos bate
        let items = vec![item("A", 0.1, None, false), item("B", 0.2, None, false)];
        assert!(validate_invoice("Fatura", "2026-12-20", 0.3, &items).is_ok());
        let items = vec![item("A", 10.0, None, false), item("B", 20.0, None, false)];
        assert!(validate_invoice("Fatura", "2026-12-20", 30.01, &items).is_err());
        assert!(validate_invoice("Fatura", "2026-12-20", 29.99, &items).is_err());
    }

    #[test]
    fn rejects_bad_input() {
        let ok = vec![item("A", 10.0, None, false)];
        assert!(validate_invoice(" ", "2026-12-20", 10.0, &ok).is_err());
        assert!(validate_invoice("F", "20/12/2026", 10.0, &ok).is_err());
        assert!(validate_invoice("F", "2026-12-20", 0.0, &[]).is_err());
        assert!(validate_invoice("F", "2026-12-20", 10.0, &[]).is_err());
        assert!(validate_invoice("F", "2026-12-20", 10.0, &[item("", 10.0, None, false)]).is_err());
        assert!(validate_invoice("F", "2026-12-20", 10.0, &[item("A", 10.0, None, false), item("Z", 0.0, None, false)]).is_err());
        assert!(validate_invoice("F", "2026-12-20", 0.004, &[item("A", 0.004, None, false)]).is_err());
    }

    #[test]
    fn validates_parcela() {
        let v = |p: Option<(i64, i64)>| validate_invoice("F", "2026-12-20", 10.0, &[item("A", 10.0, p, false)]);
        assert!(v(Some((1, 1))).is_ok());
        assert!(v(Some((3, 10))).is_ok());
        assert!(v(Some((10, 10))).is_ok());
        assert!(v(Some((0, 10))).is_err());
        assert!(v(Some((11, 10))).is_err());
        assert!(v(Some((-1, 2))).is_err());
        assert!(v(Some((999, 999))).is_ok());
        assert!(v(Some((1, 1000))).is_err());
        assert!(v(Some((i64::MAX, i64::MAX))).is_err());
        let mut half = item("A", 10.0, None, false);
        half.installment_index = Some(1);
        assert!(validate_invoice("F", "2026-12-20", 10.0, &[half]).is_err());
    }

    fn prev(name: &str, parcela: Option<(i64, i64)>, is_fixed: bool) -> SuggestedInvoiceItem {
        SuggestedInvoiceItem {
            name: name.to_string(),
            amount: 42.5,
            tags: vec![TagRef { id: 7, name: "Lazer".to_string(), icon: None, color: "violet".to_string() }],
            installment_index: parcela.map(|p| p.0),
            installment_count: parcela.map(|p| p.1),
            is_fixed,
        }
    }

    #[test]
    fn autofill_rule() {
        let items = vec![
            prev("Parcelado em andamento", Some((2, 10)), false),
            prev("Última parcela", Some((10, 10)), false),
            prev("Avulso", None, false),
            prev("Academia", None, true),
            prev("Fixo parcelado", Some((3, 12)), true),
            prev("Fixo que terminou", Some((12, 12)), true),
        ];
        let next = next_invoice_items(&items);
        let summary: Vec<(&str, Option<i64>, Option<i64>, bool)> = next
            .iter()
            .map(|i| (i.name.as_str(), i.installment_index, i.installment_count, i.is_fixed))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("Parcelado em andamento", Some(3), Some(10), false),
                ("Academia", None, None, true),
                ("Fixo parcelado", Some(4), Some(12), true),
                ("Fixo que terminou", None, None, true),
            ]
        );
        // copia valor e tags
        assert_eq!(next[0].amount, 42.5);
        assert_eq!(next[0].tags, vec![TagRef { id: 7, name: "Lazer".to_string(), icon: None, color: "violet".to_string() }]);
    }

    #[test]
    fn out_of_range_parcela_deserializes_and_fails_validation() {
        // número enorme vindo do JS (Number("99999999999999999999") = 1e20) não cabe em i64:
        // não pode quebrar a desserialização com erro cru, e sim cair na validação de parcela
        let raw = r#"{"name":"A","amount":10,"tagIds":[],"installmentIndex":1,"installmentCount":100000000000000000000,"isFixed":false}"#;
        let it: InvoiceItemInput = serde_json::from_str(raw).expect("desserializa");
        assert_eq!((it.installment_index, it.installment_count), (Some(1), Some(0)));
        let err = validate_invoice("F", "2026-12-20", 10.0, &[it]).unwrap_err();
        assert!(err.contains("parcela inválida"), "{err}");

        let frac: InvoiceItemInput =
            serde_json::from_str(r#"{"name":"A","amount":10,"installmentIndex":1.5,"installmentCount":3}"#).expect("desserializa");
        assert!(validate_invoice("F", "2026-12-20", 10.0, &[frac]).is_err());

        let none: InvoiceItemInput =
            serde_json::from_str(r#"{"name":"A","amount":10,"installmentIndex":null}"#).expect("desserializa");
        assert_eq!((none.installment_index, none.installment_count), (None, None));
        assert!(validate_invoice("F", "2026-12-20", 10.0, &[none]).is_ok());
    }

    #[test]
    fn autofill_empty() {
        assert!(next_invoice_items(&[]).is_empty());
    }
}
