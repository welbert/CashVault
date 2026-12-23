use crate::db;
use crate::models::{TagRef, Transaction};
use crate::AppState;
use chrono::{Datelike, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension, ToSql};
use std::collections::HashMap;
use tauri::State;

/// `invoice_name` via subquery (em vez de JOIN) pra a mesma lista de colunas servir
/// tanto à query simples quanto à com JOIN em transaction_tags + DISTINCT.
/// `is_yield_launch`: mesma regra do "lançado" de `commands/yields.rs::find_launch`
/// (entrada `in` com a tag da regra de rendimento ativa). `has_yield_tag`: a mesma tag em
/// qualquer tipo — bloqueia a troca entrada ↔ saída (ver `type_switch_block_reason`).
const SELECT_COLUMNS: &str = "id, user_id, type, name, date, amount, installment_group_id, installment_index, installment_count,
     invoice_id, (SELECT i.name FROM invoices i WHERE i.id = transactions.invoice_id) AS invoice_name,
     invoice_installment_index, invoice_installment_count, is_fixed, bill_id,
     (transactions.type = 'in' AND EXISTS (
        SELECT 1 FROM yield_settings ys JOIN transaction_tags yt ON yt.tag_id = ys.tag_id
        WHERE ys.user_id = transactions.user_id AND ys.enabled = 1 AND yt.transaction_id = transactions.id
     )) AS is_yield_launch,
     EXISTS (
        SELECT 1 FROM yield_settings ys JOIN transaction_tags yt ON yt.tag_id = ys.tag_id
        WHERE ys.user_id = transactions.user_id AND ys.enabled = 1 AND yt.transaction_id = transactions.id
     ) AS has_yield_tag";

fn map_row(row: &rusqlite::Row) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: row.get(0)?,
        user_id: row.get(1)?,
        kind: row.get(2)?,
        name: row.get(3)?,
        date: row.get(4)?,
        amount: row.get(5)?,
        installment_group_id: row.get(6)?,
        installment_index: row.get(7)?,
        installment_count: row.get(8)?,
        invoice_id: row.get(9)?,
        invoice_name: row.get(10)?,
        invoice_installment_index: row.get(11)?,
        invoice_installment_count: row.get(12)?,
        is_fixed: row.get(13)?,
        bill_id: row.get(14)?,
        is_yield_launch: row.get(15)?,
        has_yield_tag: row.get(16)?,
        tags: Vec::new(),
    })
}

/// Busca as tags de todas as transações informadas em uma única query e as
/// atribui ao campo `tags` de cada uma (evita N+1 quando a lista é grande).
pub(crate) fn attach_tags(conn: &Connection, mut txns: Vec<Transaction>) -> Result<Vec<Transaction>, String> {
    if txns.is_empty() {
        return Ok(txns);
    }
    let ids: Vec<i64> = txns.iter().map(|t| t.id).collect();
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!(
        "SELECT tt.transaction_id, t.id, t.name, t.icon, t.color FROM transaction_tags tt
         JOIN tags t ON t.id = tt.tag_id
         WHERE tt.transaction_id IN ({placeholders})
         ORDER BY t.name"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let id_params: Vec<&dyn ToSql> = ids.iter().map(|id| id as &dyn ToSql).collect();

    let mut by_txn: HashMap<i64, Vec<TagRef>> = HashMap::new();
    let rows = stmt
        .query_map(id_params.as_slice(), |row| {
            Ok((row.get::<_, i64>(0)?, TagRef { id: row.get(1)?, name: row.get(2)?, icon: row.get(3)?, color: row.get(4)? }))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (txn_id, tag) = row.map_err(|e| e.to_string())?;
        by_txn.entry(txn_id).or_default().push(tag);
    }

    for t in txns.iter_mut() {
        if let Some(tags) = by_txn.remove(&t.id) {
            t.tags = tags;
        }
    }
    Ok(txns)
}

/// Vincula a tag ao lançamento só se ela for do mesmo perfil do lançamento — id de tag
/// de outro perfil (ou inexistente) é ignorado, como em `invoices.rs`.
const INSERT_OWN_TAG_SQL: &str = "INSERT OR IGNORE INTO transaction_tags (transaction_id, tag_id)
     SELECT ?1, id FROM tags WHERE id = ?2 AND user_id = (SELECT user_id FROM transactions WHERE id = ?1)";

fn replace_transaction_tags(conn: &Connection, transaction_id: i64, tag_ids: &[i64]) -> Result<(), String> {
    conn.execute("DELETE FROM transaction_tags WHERE transaction_id = ?1", params![transaction_id])
        .map_err(|e| e.to_string())?;
    for tag_id in tag_ids {
        conn.execute(INSERT_OWN_TAG_SQL, params![transaction_id, tag_id])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn resolve_date_range(
    year: Option<i64>,
    month: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
) -> (String, String) {
    if let (Some(s), Some(e)) = (&start_date, &end_date) {
        return (s.clone(), e.clone());
    }
    match (year, month) {
        (Some(y), Some(m)) => (format!("{y:04}-{m:02}-01"), db::month_end_date(y, m)),
        (Some(y), None) => (format!("{y:04}-01-01"), format!("{y:04}-12-31")),
        _ => ("0001-01-01".to_string(), "9999-12-31".to_string()),
    }
}

fn validate_transaction_input(kind: &str, name: &str, amount: f64) -> Result<(), String> {
    if kind != "in" && kind != "out" {
        return Err("Tipo inválido".to_string());
    }
    if name.trim().is_empty() {
        return Err("Nome não pode ser vazio".to_string());
    }
    if amount <= 0.0 {
        return Err("Valor deve ser maior que zero".to_string());
    }
    Ok(())
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .expect("data válida")
        .pred_opt()
        .expect("data válida")
        .day()
}

fn add_months_clamped(date: NaiveDate, months: i32) -> NaiveDate {
    let total_months = date.month0() as i32 + months;
    let year = date.year() + total_months.div_euclid(12);
    let month = (total_months.rem_euclid(12) + 1) as u32;
    let day = date.day().min(days_in_month(year, month));
    NaiveDate::from_ymd_opt(year, month, day).expect("data válida")
}

/// Lançamentos do perfil com `start <= date <= end` (datas ISO, extremos inclusos),
/// mais recentes primeiro. `tag_ids` não vazio casa QUALQUER uma das tags (OR).
pub(crate) fn list_transactions_in(
    conn: &Connection,
    user_id: i64,
    start: &str,
    end: &str,
    tag_ids: Option<&[i64]>,
) -> Result<Vec<Transaction>, String> {
    let result: Result<Vec<Transaction>, rusqlite::Error> = match tag_ids.filter(|ids| !ids.is_empty()) {
        Some(ids) => {
            let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            let sql = format!(
                "SELECT DISTINCT {SELECT_COLUMNS} FROM transactions
                 JOIN transaction_tags ON transaction_tags.transaction_id = transactions.id
                 WHERE user_id = ? AND date >= ? AND date <= ? AND transaction_tags.tag_id IN ({placeholders})
                 ORDER BY date DESC, id DESC"
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let mut all_params: Vec<&dyn ToSql> = vec![&user_id, &start, &end];
            for id in ids {
                all_params.push(id);
            }
            let rows = stmt.query_map(all_params.as_slice(), map_row).map_err(|e| e.to_string())?;
            rows.collect()
        }
        None => {
            let sql =
                format!("SELECT {SELECT_COLUMNS} FROM transactions WHERE user_id = ?1 AND date >= ?2 AND date <= ?3 ORDER BY date DESC, id DESC");
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let rows = stmt.query_map(params![user_id, start, end], map_row).map_err(|e| e.to_string())?;
            rows.collect()
        }
    };
    let rows = result.map_err(|e| e.to_string())?;

    attach_tags(conn, rows)
}

/// Período: `start_date` + `end_date` (intervalo livre — Movimentações usa sempre
/// este, inclusive pros atalhos "30 dias" etc.) têm precedência sobre `year`/`month`.
#[tauri::command]
pub fn list_transactions(
    user_id: i64,
    year: Option<i64>,
    month: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    tag_ids: Option<Vec<i64>>,
    state: State<AppState>,
) -> Result<Vec<Transaction>, String> {
    let conn = state.db.lock().unwrap();
    let (start, end) = resolve_date_range(year, month, start_date, end_date);
    list_transactions_in(&conn, user_id, &start, &end, tag_ids.as_deref())
}

#[tauri::command]
pub fn create_transaction(
    user_id: i64,
    kind: String,
    name: String,
    date: String,
    amount: f64,
    tag_ids: Option<Vec<i64>>,
    state: State<AppState>,
) -> Result<i64, String> {
    validate_transaction_input(&kind, &name, amount)?;
    let conn = state.db.lock().unwrap();
    conn.execute(
        "INSERT INTO transactions (user_id, type, name, date, amount) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![user_id, kind, name.trim(), date, amount],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    replace_transaction_tags(&conn, id, &tag_ids.unwrap_or_default())?;
    Ok(id)
}

#[tauri::command]
pub fn create_installment_purchase(
    user_id: i64,
    name: String,
    first_date: String,
    total_amount: f64,
    installment_count: i64,
    tag_ids: Option<Vec<i64>>,
    state: State<AppState>,
) -> Result<Vec<i64>, String> {
    if name.trim().is_empty() {
        return Err("Nome não pode ser vazio".to_string());
    }
    if total_amount <= 0.0 {
        return Err("Valor deve ser maior que zero".to_string());
    }
    if installment_count < 2 {
        return Err("Número de parcelas deve ser 2 ou mais".to_string());
    }
    let base_date = NaiveDate::parse_from_str(&first_date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    let per_installment = ((total_amount / installment_count as f64) * 100.0).round() / 100.0;
    let total_cents = (total_amount * 100.0).round();

    let mut conn = state.db.lock().unwrap();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut ids = Vec::new();
    let mut running_cents = 0.0;
    let mut group_id: Option<i64> = None;

    for i in 0..installment_count {
        // a última parcela absorve o resto do arredondamento pra soma bater exatamente com total_amount
        let value = if i == installment_count - 1 {
            (total_cents - running_cents) / 100.0
        } else {
            per_installment
        };
        running_cents += (value * 100.0).round();
        let inst_date = add_months_clamped(base_date, i as i32);

        let new_id = if i == 0 {
            // installment_group_id ainda não existe na primeira parcela (só nasce com o próprio id),
            // e a CHECK constraint exige as 3 colunas juntas nulas ou juntas preenchidas — insere
            // tudo NULL e completa com UPDATE depois de saber o id.
            tx.execute(
                "INSERT INTO transactions (user_id, type, name, date, amount)
                 VALUES (?1, 'out', ?2, ?3, ?4)",
                params![
                    user_id,
                    name.trim(),
                    inst_date.format("%Y-%m-%d").to_string(),
                    value
                ],
            )
            .map_err(|e| e.to_string())?;
            let id = tx.last_insert_rowid();
            group_id = Some(id);
            tx.execute(
                "UPDATE transactions SET installment_group_id = ?1, installment_index = 1, installment_count = ?2 WHERE id = ?1",
                params![id, installment_count],
            )
            .map_err(|e| e.to_string())?;
            id
        } else {
            tx.execute(
                "INSERT INTO transactions (user_id, type, name, date, amount, installment_group_id, installment_index, installment_count)
                 VALUES (?1, 'out', ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    user_id,
                    name.trim(),
                    inst_date.format("%Y-%m-%d").to_string(),
                    value,
                    group_id,
                    i + 1,
                    installment_count
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.last_insert_rowid()
        };
        if let Some(tag_id_list) = &tag_ids {
            for tag_id in tag_id_list {
                tx.execute(INSERT_OWN_TAG_SQL, params![new_id, tag_id])
                    .map_err(|e| e.to_string())?;
            }
        }
        ids.push(new_id);
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(ids)
}

/// Item de fatura não pode ser editado/removido sozinho (quebraria a soma da
/// fatura) — só pela fatura inteira (commands/invoices.rs).
fn reject_invoice_item(conn: &Connection, id: i64) -> Result<(), String> {
    let invoice_id: Option<i64> = conn
        .query_row("SELECT invoice_id FROM transactions WHERE id = ?1", params![id], |row| row.get(0))
        .unwrap_or(None);
    if invoice_id.is_some() {
        return Err("Este lançamento é item de uma fatura — edite ou exclua pela fatura.".to_string());
    }
    Ok(())
}

/// Por que o tipo (entrada ↔ saída) deste lançamento não pode ser trocado, ou None se pode:
/// - parcela de compra parcelada: o grupo inteiro é uma saída; trocar uma parcela só quebraria o grupo;
/// - item de fatura: a soma da fatura (sempre saída) quebraria;
/// - pagamento de conta fixa (`bill_id`): o "pago" da conta é derivado dessa saída; virar entrada não faz sentido;
/// - lançamento de rendimento: o "lançado" do mês é a entrada com a tag da regra; virar saída
///   faria o mês parecer não lançado e permitiria lançar de novo;
/// - saída com a tag da regra de rendimento: virar entrada a transformaria num segundo
///   "lançado" do mês (`yields.rs::find_launch` procura entrada + tag no mês).
pub(crate) fn type_switch_block_reason(conn: &Connection, id: i64) -> Result<Option<&'static str>, String> {
    // reusa SELECT_COLUMNS pra `is_yield_launch` seguir exatamente a mesma regra da listagem
    let row = conn
        .query_row(
            &format!(
                "SELECT installment_group_id, invoice_id, bill_id, is_yield_launch, has_yield_tag FROM (SELECT {SELECT_COLUMNS} FROM transactions WHERE id = ?1)"
            ),
            params![id],
            |r| {
                Ok((
                    r.get::<_, Option<i64>>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((group, invoice, bill, is_yield, has_yield_tag)) = row else {
        return Err("Lançamento não encontrado".to_string());
    };
    Ok(if group.is_some() {
        Some("Lançamento parcelado — o tipo não pode ser trocado.")
    } else if invoice.is_some() {
        Some("Item de fatura — o tipo não pode ser trocado.")
    } else if bill.is_some() {
        Some("Pagamento de conta fixa — o tipo não pode ser trocado.")
    } else if is_yield {
        Some("Lançamento de rendimento do caixa — o tipo não pode ser trocado.")
    } else if has_yield_tag {
        Some("Lançamento com a tag do rendimento do caixa — o tipo não pode ser trocado (viraria um segundo rendimento do mês).")
    } else {
        None
    })
}

pub(crate) fn update_transaction_in(
    conn: &Connection,
    id: i64,
    kind: Option<&str>,
    name: &str,
    date: &str,
    amount: f64,
    tag_ids: Option<&[i64]>,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Nome não pode ser vazio".to_string());
    }
    if amount <= 0.0 {
        return Err("Valor deve ser maior que zero".to_string());
    }
    reject_invoice_item(conn, id)?;
    if let Some(k) = kind {
        if k != "in" && k != "out" {
            return Err("Tipo inválido".to_string());
        }
        let current: String = conn
            .query_row("SELECT type FROM transactions WHERE id = ?1", params![id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if current != k {
            if let Some(reason) = type_switch_block_reason(conn, id)? {
                return Err(reason.to_string());
            }
        }
    }
    conn.execute(
        "UPDATE transactions SET name = ?1, date = ?2, amount = ?3, type = COALESCE(?4, type), updated_at = datetime('now') WHERE id = ?5",
        params![name.trim(), date, amount, kind, id],
    )
    .map_err(|e| e.to_string())?;
    if let Some(ids) = tag_ids {
        replace_transaction_tags(conn, id, ids)?;
    }
    Ok(())
}

/// `kind` (opcional): troca entrada ↔ saída — rejeitado nos casos de `type_switch_block_reason`.
/// `None` mantém o tipo (chamadas antigas, edição do rendimento no Dashboard).
#[tauri::command]
pub fn update_transaction(
    id: i64,
    kind: Option<String>,
    name: String,
    date: String,
    amount: f64,
    tag_ids: Option<Vec<i64>>,
    state: State<AppState>,
) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    update_transaction_in(&conn, id, kind.as_deref(), &name, &date, amount, tag_ids.as_deref())
}

pub(crate) fn set_transaction_tags_in(conn: &Connection, id: i64, tag_ids: &[i64]) -> Result<(), String> {
    let exists: Option<i64> = conn
        .query_row("SELECT id FROM transactions WHERE id = ?1", params![id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if exists.is_none() {
        return Err("Lançamento não encontrado".to_string());
    }
    reject_invoice_item(conn, id)?;
    replace_transaction_tags(conn, id, tag_ids)?;
    conn.execute("UPDATE transactions SET updated_at = datetime('now') WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Troca só as tags de um lançamento (chip "+ Adicionar tag" de Movimentações).
/// Item de fatura é rejeitado — as tags dele mudam pela fatura.
#[tauri::command]
pub fn set_transaction_tags(id: i64, tag_ids: Vec<i64>, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    set_transaction_tags_in(&conn, id, &tag_ids)
}

#[tauri::command]
pub fn delete_transaction(id: i64, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    reject_invoice_item(&conn, id)?;
    conn.execute("DELETE FROM transactions WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_installment_group(group_id: i64, state: State<AppState>) -> Result<usize, String> {
    let conn = state.db.lock().unwrap();
    conn.execute("DELETE FROM transactions WHERE installment_group_id = ?1", params![group_id])
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_installment_group_name(group_id: i64, name: String, state: State<AppState>) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Nome não pode ser vazio".to_string());
    }
    let conn = state.db.lock().unwrap();
    conn.execute(
        "UPDATE transactions SET name = ?1, updated_at = datetime('now') WHERE installment_group_id = ?2",
        params![name.trim(), group_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn list_installment_group(group_id: i64, state: State<AppState>) -> Result<Vec<Transaction>, String> {
    let conn = state.db.lock().unwrap();
    let sql = format!("SELECT {SELECT_COLUMNS} FROM transactions WHERE installment_group_id = ?1 ORDER BY installment_index");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![group_id], map_row)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    attach_tags(&conn, rows)
}

#[tauri::command]
pub fn get_years_with_data(user_id: i64, state: State<AppState>) -> Result<Vec<i64>, String> {
    let conn = state.db.lock().unwrap();
    db::years_with_data(&conn, user_id)
}

#[tauri::command]
pub fn get_months_with_data(user_id: i64, year: i64, state: State<AppState>) -> Result<Vec<i64>, String> {
    let conn = state.db.lock().unwrap();
    db::months_with_data(&conn, user_id, year)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_connection;
    use std::path::PathBuf;

    /// Perfil 1 com: 1 avulsa (saída), 1 grupo de 2 parcelas, 1 item de fatura, 1 pagamento
    /// de conta, 1 entrada de rendimento (tag da regra ativa) e 1 entrada comum com a mesma
    /// tag mas sem a regra no perfil 2.
    fn setup() -> Connection {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute_batch(
            "INSERT INTO users (name) VALUES ('A'), ('B');
             INSERT INTO tags (user_id, name) VALUES (1, 'Rendimento'), (1, 'Mercado'), (2, 'Rendimento');
             INSERT INTO yield_settings (user_id, enabled, tag_id) VALUES (1, 1, 1);
             INSERT INTO cards (user_id, name) VALUES (1, 'Cartão');
             INSERT INTO invoices (user_id, card_id, name, date, total) VALUES (1, 1, 'Fatura', '2026-12-10', 50);
             INSERT INTO bills (user_id, name, frequency, estimated_value) VALUES (1, 'Luz', 'monthly', 100);
             INSERT INTO transactions (id, user_id, type, name, date, amount) VALUES (1, 1, 'out', 'Avulsa', '2026-12-01', 10);
             INSERT INTO transactions (id, user_id, type, name, date, amount, installment_group_id, installment_index, installment_count)
               VALUES (2, 1, 'out', 'TV', '2026-12-05', 100, 2, 1, 2), (3, 1, 'out', 'TV', '2027-01-05', 100, 2, 2, 2);
             INSERT INTO transactions (id, user_id, type, name, date, amount, invoice_id) VALUES (4, 1, 'out', 'Item', '2026-12-10', 50, 1);
             INSERT INTO transactions (id, user_id, type, name, date, amount, bill_id, bill_year, bill_month)
               VALUES (5, 1, 'out', 'Luz', '2026-12-12', 100, 1, 2026, 12);
             INSERT INTO transactions (id, user_id, type, name, date, amount) VALUES (6, 1, 'in', 'Rendimento dez/2026', '2026-12-31', 80);
             INSERT INTO transaction_tags (transaction_id, tag_id) VALUES (6, 1);
             INSERT INTO transactions (id, user_id, type, name, date, amount) VALUES (7, 2, 'in', 'Juros', '2026-12-31', 5);
             INSERT INTO transaction_tags (transaction_id, tag_id) VALUES (7, 3);",
        )
        .unwrap();
        conn
    }

    fn kind_of(conn: &Connection, id: i64) -> String {
        conn.query_row("SELECT type FROM transactions WHERE id = ?1", params![id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn list_range_is_inclusive_on_both_ends() {
        let conn = setup();
        let ids = |start: &str, end: &str| -> Vec<i64> {
            list_transactions_in(&conn, 1, start, end, None).unwrap().iter().map(|t| t.id).collect()
        };
        assert_eq!(ids("2026-12-01", "2026-12-05"), vec![2, 1]);
        assert_eq!(ids("2026-12-02", "2026-12-04"), Vec::<i64>::new());
        assert_eq!(ids("2026-12-31", "2027-01-05"), vec![3, 6]);
        // tag filter keeps the range
        let tagged: Vec<i64> = list_transactions_in(&conn, 1, "2026-12-01", "2026-12-30", Some(&[1])).unwrap().iter().map(|t| t.id).collect();
        assert!(tagged.is_empty());
    }

    #[test]
    fn list_exposes_bill_and_yield_flags() {
        let conn = setup();
        let all = list_transactions_in(&conn, 1, "0001-01-01", "9999-12-31", None).unwrap();
        let get = |id: i64| all.iter().find(|t| t.id == id).unwrap();
        assert_eq!(get(5).bill_id, Some(1));
        assert!(get(6).is_yield_launch);
        assert!(!get(1).is_yield_launch);
        // perfil 2 não tem regra de rendimento: a mesma tag não marca nada
        let other = list_transactions_in(&conn, 2, "0001-01-01", "9999-12-31", None).unwrap();
        assert!(!other[0].is_yield_launch);
    }

    #[test]
    fn resolve_date_range_prefers_explicit_range() {
        assert_eq!(
            resolve_date_range(Some(2026), Some(12), Some("2026-11-23".into()), Some("2026-12-22".into())),
            ("2026-11-23".to_string(), "2026-12-22".to_string())
        );
        assert_eq!(resolve_date_range(Some(2026), Some(2), None, None), ("2026-02-01".to_string(), "2026-02-28".to_string()));
        assert_eq!(resolve_date_range(Some(2026), None, None, None), ("2026-01-01".to_string(), "2026-12-31".to_string()));
    }

    #[test]
    fn type_switch_allowed_for_plain_entry() {
        let conn = setup();
        update_transaction_in(&conn, 1, Some("in"), "Avulsa", "2026-12-01", 10.0, None).unwrap();
        assert_eq!(kind_of(&conn, 1), "in");
        // None mantém o tipo
        update_transaction_in(&conn, 1, None, "Avulsa", "2026-12-01", 10.0, None).unwrap();
        assert_eq!(kind_of(&conn, 1), "in");
        assert!(update_transaction_in(&conn, 1, Some("x"), "Avulsa", "2026-12-01", 10.0, None).is_err());
    }

    #[test]
    fn type_switch_blocked_for_group_invoice_bill_and_yield() {
        let conn = setup();
        for (id, to) in [(2, "in"), (4, "in"), (5, "in"), (6, "out")] {
            let before = kind_of(&conn, id);
            assert!(update_transaction_in(&conn, id, Some(to), "X", "2026-12-01", 1.0, None).is_err(), "id {id}");
            assert_eq!(kind_of(&conn, id), before);
        }
        // mesmo tipo (sem troca) continua editável nesses casos, exceto item de fatura
        update_transaction_in(&conn, 2, Some("out"), "TV nova", "2026-12-05", 100.0, None).unwrap();
        update_transaction_in(&conn, 5, Some("out"), "Luz", "2026-12-12", 120.0, None).unwrap();
        update_transaction_in(&conn, 6, Some("in"), "Rendimento dez/2026", "2026-12-31", 81.0, None).unwrap();
        assert!(update_transaction_in(&conn, 4, Some("out"), "Item", "2026-12-10", 50.0, None).is_err());
    }

    #[test]
    fn set_transaction_tags_replaces_and_rejects_invoice_items() {
        let conn = setup();
        set_transaction_tags_in(&conn, 1, &[2]).unwrap();
        let tags: Vec<i64> = list_transactions_in(&conn, 1, "2026-12-01", "2026-12-01", None).unwrap()[0].tags.iter().map(|t| t.id).collect();
        assert_eq!(tags, vec![2]);
        set_transaction_tags_in(&conn, 1, &[]).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM transaction_tags WHERE transaction_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        assert!(set_transaction_tags_in(&conn, 4, &[2]).is_err());
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM transaction_tags WHERE transaction_id = 4", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        assert!(set_transaction_tags_in(&conn, 999, &[2]).is_err());
    }

    #[test]
    fn tags_from_another_profile_are_ignored() {
        let conn = setup();
        // tag 3 é do perfil 2, 999 não existe: só a 2 (do perfil 1) é gravada
        set_transaction_tags_in(&conn, 1, &[2, 3, 999]).unwrap();
        let ids: Vec<i64> = conn
            .prepare("SELECT tag_id FROM transaction_tags WHERE transaction_id = 1 ORDER BY tag_id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(ids, vec![2]);
        // mesmo filtro na edição completa
        update_transaction_in(&conn, 1, None, "Avulsa", "2026-12-01", 10.0, Some(&[3])).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM transaction_tags WHERE transaction_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn type_switch_blocked_for_expense_with_yield_tag() {
        let conn = setup();
        // saída do perfil 1 com a tag da regra ativa: virar entrada criaria um 2º "lançado"
        set_transaction_tags_in(&conn, 1, &[1]).unwrap();
        let err = update_transaction_in(&conn, 1, Some("in"), "Avulsa", "2026-12-01", 10.0, None).unwrap_err();
        assert!(err.contains("rendimento"), "{err}");
        assert_eq!(kind_of(&conn, 1), "out");
        let all = list_transactions_in(&conn, 1, "2026-12-01", "2026-12-01", None).unwrap();
        assert!(all[0].has_yield_tag && !all[0].is_yield_launch);
        // sem a tag, volta a poder trocar
        set_transaction_tags_in(&conn, 1, &[2]).unwrap();
        update_transaction_in(&conn, 1, Some("in"), "Avulsa", "2026-12-01", 10.0, None).unwrap();
        assert_eq!(kind_of(&conn, 1), "in");
        // perfil 2 não tem regra: a tag "Rendimento" dele não bloqueia
        update_transaction_in(&conn, 7, Some("out"), "Juros", "2026-12-31", 5.0, None).unwrap();
        assert_eq!(kind_of(&conn, 7), "out");
    }
}
