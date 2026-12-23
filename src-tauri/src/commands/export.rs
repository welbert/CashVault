use super::transactions::resolve_date_range;
use crate::AppState;
use rusqlite::{params, Connection};
use tauri::State;

/// Período: `start_date` + `end_date` (intervalo livre, extremos inclusos) têm precedência
/// sobre `year`/`month` — mesma regra de `list_transactions`, então o CSV segue exatamente o
/// período escolhido em Movimentações (mês, ano todo ou atalho "30 dias" etc.).
#[tauri::command]
pub fn export_transactions_csv(
    path: String,
    user_id: i64,
    year: Option<i64>,
    month: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    state: State<AppState>,
) -> Result<usize, String> {
    let conn = state.db.lock().unwrap();
    let (start, end) = resolve_date_range(year, month, start_date, end_date);
    let (bytes, written) = build_transactions_csv(&conn, user_id, &start, &end)?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(written)
}

/// Conteúdo do CSV (bytes) e quantas linhas de lançamento ele tem.
fn build_transactions_csv(conn: &Connection, user_id: i64, start: &str, end: &str) -> Result<(Vec<u8>, usize), String> {
    let mut stmt = conn
        .prepare(
            "SELECT type, name, date, amount,
                    COALESCE(installment_index, invoice_installment_index),
                    COALESCE(installment_count, invoice_installment_count)
             FROM transactions WHERE user_id = ?1 AND date >= ?2 AND date <= ?3
             ORDER BY date, id",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![user_id, start, end], |row| {
            let kind: String = row.get(0)?;
            let name: String = row.get(1)?;
            let date: String = row.get(2)?;
            let amount: f64 = row.get(3)?;
            let idx: Option<i64> = row.get(4)?;
            let count: Option<i64> = row.get(5)?;
            Ok((kind, name, date, amount, idx, count))
        })
        .map_err(|e| e.to_string())?;

    let mut wtr = csv::Writer::from_writer(vec![]);
    wtr.write_record(["tipo", "nome", "data", "valor", "parcela"])
        .map_err(|e| e.to_string())?;

    let mut written = 0usize;
    for row in rows {
        let (kind, name, date, amount, idx, count) = row.map_err(|e| e.to_string())?;
        let parcela = match (idx, count) {
            (Some(i), Some(c)) => format!("{i}/{c}"),
            _ => String::new(),
        };
        let tipo = if kind == "in" { "entrada" } else { "saida" };
        wtr.write_record([tipo, &name, &date, &format!("{amount:.2}"), &parcela])
            .map_err(|e| e.to_string())?;
        written += 1;
    }

    let bytes = wtr.into_inner().map_err(|e| e.to_string())?;
    Ok((bytes, written))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_connection;
    use std::path::PathBuf;

    #[test]
    fn csv_respects_inclusive_date_range() {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute("INSERT INTO users (name) VALUES ('A'), ('B')", []).unwrap();
        conn.execute_batch(
            "INSERT INTO transactions (user_id, type, name, date, amount) VALUES
               (1, 'out', 'Antes', '2026-11-22', 1),
               (1, 'out', 'Inicio', '2026-11-23', 2),
               (1, 'in',  'Fim', '2026-12-22', 3),
               (1, 'out', 'Depois', '2026-12-23', 4),
               (2, 'out', 'Outro perfil', '2026-12-01', 5);",
        )
        .unwrap();
        let (bytes, n) = build_transactions_csv(&conn, 1, "2026-11-23", "2026-12-22").unwrap();
        assert_eq!(n, 2);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("saida,Inicio,2026-11-23,2.00,"));
        assert!(text.contains("entrada,Fim,2026-12-22,3.00,"));
        assert!(!text.contains("Antes") && !text.contains("Depois") && !text.contains("Outro perfil"));
    }
}
