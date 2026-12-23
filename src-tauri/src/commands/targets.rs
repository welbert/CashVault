use crate::db;
use crate::models::{Target, TargetsOverview};
use crate::AppState;
use rusqlite::{params, Connection};
use tauri::State;

/// Teto do ícone em caracteres (um emoji com seletor/ZWJ ocupa vários code points) — mesmo das tags.
const ICON_MAX_CHARS: usize = 16;

/// Linha de `targets` como está no banco (`priority` não é lida: a coluna ficou da fila
/// de prioridade da v0.5.0 e não entra mais em nenhum cálculo).
struct TargetRow {
    id: i64,
    user_id: i64,
    kind: String,
    name: String,
    icon: Option<String>,
    target_value: f64,
    is_primary: bool,
    completed_at: Option<String>,
}

/// Quanto o saldo cobre de um valor (ver `coverage`).
#[derive(Debug, PartialEq)]
struct Coverage {
    covered: f64,
    pct: f64,
    missing: f64,
    surplus: f64,
}

fn to_cents(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

fn from_cents(c: i64) -> f64 {
    c as f64 / 100.0
}

/// Compara um valor com o saldo **inteiro** (cada meta/compra é comparada sozinha com o
/// caixa todo, sem dividir o saldo entre elas): `covered = clamp(saldo, 0, valor)`,
/// `missing = max(valor − saldo, 0)`, `surplus = max(saldo − valor, 0)`, `pct` = covered/valor.
/// Em centavos inteiros, pra resíduo de float não virar "falta R$ 0,00".
fn coverage_cents(saldo_c: i64, value_c: i64) -> Coverage {
    let value_c = value_c.max(0);
    let covered = saldo_c.clamp(0, value_c);
    let pct = if value_c > 0 { (covered as f64 / value_c as f64 * 100.0).clamp(0.0, 100.0) } else { 0.0 };
    Coverage {
        covered: from_cents(covered),
        pct,
        missing: from_cents(value_c - covered),
        surplus: from_cents((saldo_c - value_c).max(0)),
    }
}

fn coverage(saldo: f64, value: f64) -> Coverage {
    coverage_cents(to_cents(saldo), to_cents(value))
}

/// Linha "Todos os objetivos juntos": soma dos valores ativos (metas + compras não
/// concluídas) contra o mesmo saldo — mostra se tudo cabe no caixa ao mesmo tempo.
fn overview(saldo: f64, active_values: &[f64]) -> TargetsOverview {
    let total_c: i64 = active_values.iter().map(|&v| to_cents(v).max(0)).sum();
    let c = coverage_cents(to_cents(saldo), total_c);
    TargetsOverview {
        count: active_values.len() as i64,
        total_value: from_cents(total_c),
        saldo,
        pct: c.pct,
        missing: c.missing,
        surplus: c.surplus,
    }
}

/// Ordem de cadastro (`id`) — a mesma do fallback da principal.
fn query_rows(conn: &Connection, user_id: i64) -> Result<Vec<TargetRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, user_id, kind, name, icon, target_value, is_primary, completed_at
             FROM targets WHERE user_id = ?1 ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id], |row| {
            Ok(TargetRow {
                id: row.get(0)?,
                user_id: row.get(1)?,
                kind: row.get(2)?,
                name: row.get(3)?,
                icon: row.get(4)?,
                target_value: row.get(5)?,
                is_primary: row.get(6)?,
                completed_at: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Todos os itens do perfil: primeiro os ativos em ordem de cadastro, cada um comparado com
/// o saldo inteiro; depois as compras concluídas (mais antigas primeiro), com 100% e sem falta/sobra.
fn compute_targets(conn: &Connection, user_id: i64) -> Result<Vec<Target>, String> {
    let saldo = db::current_saldo(conn, user_id)?;
    let (active, mut completed): (Vec<TargetRow>, Vec<TargetRow>) =
        query_rows(conn, user_id)?.into_iter().partition(|r| r.completed_at.is_none());
    completed.sort_by(|a, b| a.completed_at.cmp(&b.completed_at).then(a.id.cmp(&b.id)));

    let mut out = Vec::with_capacity(active.len() + completed.len());
    for row in active {
        let c = coverage(saldo, row.target_value);
        out.push(Target {
            id: row.id,
            user_id: row.user_id,
            kind: row.kind,
            name: row.name,
            icon: row.icon,
            target_value: row.target_value,
            current_saldo: saldo,
            covered: c.covered,
            pct: c.pct,
            missing: c.missing,
            surplus: c.surplus,
            is_primary: row.is_primary,
            completed_at: None,
        });
    }
    for row in completed {
        out.push(Target {
            id: row.id,
            user_id: row.user_id,
            kind: row.kind,
            name: row.name,
            icon: row.icon,
            target_value: row.target_value,
            current_saldo: saldo,
            covered: 0.0,
            pct: 100.0,
            missing: 0.0,
            surplus: 0.0,
            is_primary: false,
            completed_at: row.completed_at,
        });
    }
    Ok(out)
}

/// Metas e compras do perfil, cada uma já comparada com o saldo inteiro; `kind` só filtra.
#[tauri::command]
pub fn list_targets(user_id: i64, kind: Option<String>, state: State<AppState>) -> Result<Vec<Target>, String> {
    let conn = state.db.lock().unwrap();
    let all = compute_targets(&conn, user_id)?;
    Ok(match kind {
        Some(k) => all.into_iter().filter(|t| t.kind == k).collect(),
        None => all,
    })
}

fn compute_overview(conn: &Connection, user_id: i64) -> Result<TargetsOverview, String> {
    let saldo = db::current_saldo(conn, user_id)?;
    let values: Vec<f64> = query_rows(conn, user_id)?
        .into_iter()
        .filter(|r| r.completed_at.is_none())
        .map(|r| r.target_value)
        .collect();
    Ok(overview(saldo, &values))
}

/// Totais da linha "Todos os objetivos juntos" (compras concluídas ficam de fora).
#[tauri::command]
pub fn get_targets_overview(user_id: i64, state: State<AppState>) -> Result<TargetsOverview, String> {
    let conn = state.db.lock().unwrap();
    compute_overview(&conn, user_id)
}

/// Marca `id` como a meta/compra principal do seu (perfil, tipo), desmarcando
/// qualquer outra do mesmo tipo — só pode haver uma principal por tipo por vez
/// (índice parcial `idx_targets_primary` garante isso a nível de banco também).
/// Compra concluída não pode ser principal.
#[tauri::command]
pub fn set_primary_target(id: i64, state: State<AppState>) -> Result<(), String> {
    let mut conn = state.db.lock().unwrap();
    let (user_id, kind, completed_at): (i64, String, Option<String>) = conn
        .query_row("SELECT user_id, kind, completed_at FROM targets WHERE id = ?1", params![id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(|_| "Meta/compra não encontrada".to_string())?;
    if completed_at.is_some() {
        return Err("Compra concluída não pode ser a principal".to_string());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("UPDATE targets SET is_primary = 0 WHERE user_id = ?1 AND kind = ?2", params![user_id, kind])
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE targets SET is_primary = 1 WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

/// Nome sem espaços nas pontas, valor > 0 e ícone vazio → `None`.
fn validate_fields(name: &str, target_value: f64, icon: Option<String>) -> Result<(String, Option<String>), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Nome não pode ser vazio".to_string());
    }
    if target_value <= 0.0 || !target_value.is_finite() {
        return Err("Valor deve ser maior que zero".to_string());
    }
    let icon = icon.map(|i| i.trim().to_string()).filter(|i| !i.is_empty());
    if icon.as_ref().is_some_and(|i| i.chars().count() > ICON_MAX_CHARS) {
        return Err("Ícone inválido".to_string());
    }
    Ok((name.to_string(), icon))
}

fn insert_target(conn: &Connection, user_id: i64, kind: &str, name: &str, target_value: f64, icon: Option<String>) -> Result<i64, String> {
    if kind != "goal" && kind != "purchase" {
        return Err("Tipo de meta inválido".to_string());
    }
    let (name, icon) = validate_fields(name, target_value, icon)?;
    conn.execute(
        "INSERT INTO targets (user_id, kind, name, target_value, icon) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![user_id, kind, name, target_value, icon],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn create_target(
    user_id: i64,
    kind: String,
    name: String,
    target_value: f64,
    icon: Option<String>,
    state: State<AppState>,
) -> Result<i64, String> {
    let conn = state.db.lock().unwrap();
    insert_target(&conn, user_id, &kind, &name, target_value, icon)
}

#[tauri::command]
pub fn update_target(id: i64, name: String, target_value: f64, icon: Option<String>, state: State<AppState>) -> Result<(), String> {
    let (name, icon) = validate_fields(&name, target_value, icon)?;
    let conn = state.db.lock().unwrap();
    conn.execute(
        "UPDATE targets SET name = ?1, target_value = ?2, icon = ?3, updated_at = datetime('now') WHERE id = ?4",
        params![name, target_value, icon, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_target(id: i64, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    conn.execute("DELETE FROM targets WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Marca/desmarca uma compra como concluída. Concluir só registra a data (não cria
/// lançamento), tira a compra da linha "Todos os objetivos juntos" e da principal (o
/// Dashboard cai para a ativa mais antiga). Reabrir só limpa `completed_at`.
fn set_completed(conn: &Connection, id: i64, completed: bool) -> Result<(), String> {
    let (kind, completed_at): (String, Option<String>) = conn
        .query_row("SELECT kind, completed_at FROM targets WHERE id = ?1", params![id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(|_| "Meta/compra não encontrada".to_string())?;
    if kind != "purchase" {
        return Err("Só compras podem ser concluídas".to_string());
    }
    if completed == completed_at.is_some() {
        return Ok(());
    }
    let sql = if completed {
        "UPDATE targets SET completed_at = datetime('now'), is_primary = 0, updated_at = datetime('now') WHERE id = ?1"
    } else {
        "UPDATE targets SET completed_at = NULL, updated_at = datetime('now') WHERE id = ?1"
    };
    conn.execute(sql, params![id]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn set_target_completed(id: i64, completed: bool, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    set_completed(&conn, id, completed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_connection;
    use std::path::PathBuf;

    fn cov(covered: f64, pct: f64, missing: f64, surplus: f64) -> Coverage {
        Coverage { covered, pct, missing, surplus }
    }

    #[test]
    fn each_target_compares_against_whole_saldo() {
        // caixa 32.382,02: a meta de 50k e o celular de 5k veem o caixa inteiro, cada um
        let goal = coverage(32382.02, 50000.0);
        assert_eq!((goal.covered, goal.missing, goal.surplus), (32382.02, 17617.98, 0.0));
        assert!((goal.pct - 64.76404).abs() < 1e-3);
        assert_eq!(coverage(32382.02, 5000.0), cov(5000.0, 100.0, 0.0, 27382.02));
        assert_eq!(coverage(100.0, 100.0), cov(100.0, 100.0, 0.0, 0.0));
    }

    #[test]
    fn non_positive_saldo_covers_nothing() {
        assert_eq!(coverage(-50.0, 100.0), cov(0.0, 0.0, 100.0, 0.0));
        assert_eq!(coverage(0.0, 100.0), cov(0.0, 0.0, 100.0, 0.0));
    }

    #[test]
    fn coverage_has_no_float_residue() {
        assert_eq!(coverage(0.1 + 0.2, 0.3), cov(0.3, 100.0, 0.0, 0.0));
        assert_eq!(coverage(0.3, 0.1 + 0.2), cov(0.3, 100.0, 0.0, 0.0));
    }

    #[test]
    fn overview_sums_active_values_against_saldo() {
        let o = overview(32382.02, &[50000.0, 5000.0, 0.01 + 0.0]);
        assert_eq!((o.count, o.total_value, o.missing, o.surplus), (3, 55000.01, 22617.99, 0.0));
        let o = overview(1000.0, &[300.0, 200.0]);
        assert_eq!((o.total_value, o.pct, o.missing, o.surplus), (500.0, 100.0, 0.0, 500.0));
        let o = overview(-10.0, &[100.0]);
        assert_eq!((o.pct, o.missing, o.surplus), (0.0, 100.0, 0.0));
        let o = overview(0.1 + 0.2, &[0.1, 0.2]);
        assert_eq!((o.total_value, o.missing, o.surplus), (0.3, 0.0, 0.0));
        let o = overview(50.0, &[]);
        assert_eq!((o.count, o.total_value, o.pct, o.missing, o.surplus), (0, 0.0, 0.0, 0.0, 50.0));
    }

    fn setup() -> Connection {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute("INSERT INTO users (name, base_balance) VALUES ('A', 1000), ('B', 0)", []).unwrap();
        conn
    }

    #[test]
    fn completed_purchases_leave_totals_and_reopen_keeps_creation_order() {
        let conn = setup();
        let goal = insert_target(&conn, 1, "goal", "Reserva", 600.0, None).unwrap();
        let phone = insert_target(&conn, 1, "purchase", "Celular", 300.0, Some("📱".into())).unwrap();
        let tv = insert_target(&conn, 1, "purchase", "TV", 1500.0, None).unwrap();
        conn.execute("UPDATE targets SET is_primary = 1 WHERE id = ?1", params![phone]).unwrap();

        let t = compute_targets(&conn, 1).unwrap();
        assert_eq!(t.iter().map(|t| t.id).collect::<Vec<_>>(), vec![goal, phone, tv]);
        // cada item contra o saldo inteiro (1000), sem dividir
        assert_eq!((t[0].covered, t[0].surplus), (600.0, 400.0));
        assert_eq!((t[1].covered, t[1].surplus), (300.0, 700.0));
        assert_eq!((t[2].covered, t[2].missing), (1000.0, 500.0));
        let o = compute_overview(&conn, 1).unwrap();
        assert_eq!((o.count, o.total_value, o.missing), (3, 2400.0, 1400.0));

        set_completed(&conn, phone, true).unwrap();
        let t = compute_targets(&conn, 1).unwrap();
        // concluída vai pro fim, 100%, e deixa de ser principal; os outros não mudam
        assert_eq!(t.iter().map(|t| t.id).collect::<Vec<_>>(), vec![goal, tv, phone]);
        assert_eq!(t[1].missing, 500.0);
        assert!(t[2].completed_at.is_some() && !t[2].is_primary && t[2].pct == 100.0);
        let o = compute_overview(&conn, 1).unwrap();
        assert_eq!((o.count, o.total_value, o.missing), (2, 2100.0, 1100.0), "concluída sai do total");
        assert!(set_completed(&conn, goal, true).is_err(), "meta não se conclui");

        set_completed(&conn, phone, false).unwrap();
        let t = compute_targets(&conn, 1).unwrap();
        assert_eq!(t.iter().map(|t| t.id).collect::<Vec<_>>(), vec![goal, phone, tv], "reaberta volta à ordem de cadastro");
        assert!(t[1].completed_at.is_none() && !t[1].is_primary);
    }

    #[test]
    fn create_validates_fields() {
        let conn = setup();
        let a = insert_target(&conn, 1, "goal", " A ", 10.0, Some("  ".into())).unwrap();
        insert_target(&conn, 2, "goal", "Outro perfil", 10.0, None).unwrap();
        let (name, icon): (String, Option<String>) =
            conn.query_row("SELECT name, icon FROM targets WHERE id = ?1", params![a], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((name.as_str(), icon), ("A", None));
        assert_eq!(compute_targets(&conn, 1).unwrap().len(), 1, "só os do perfil");
        assert!(insert_target(&conn, 1, "x", "C", 10.0, None).is_err());
        assert!(insert_target(&conn, 1, "goal", " ", 10.0, None).is_err());
        assert!(insert_target(&conn, 1, "goal", "C", 0.0, None).is_err());
        assert!(insert_target(&conn, 1, "goal", "C", 1.0, Some("x".repeat(17))).is_err());
    }
}
