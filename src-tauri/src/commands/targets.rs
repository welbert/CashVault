use crate::db;
use crate::models::Target;
use crate::AppState;
use rusqlite::{params, Connection};
use std::collections::HashSet;
use tauri::State;

/// Teto do ícone em caracteres (um emoji com seletor/ZWJ ocupa vários code points) — mesmo das tags.
const ICON_MAX_CHARS: usize = 16;

/// Linha de `targets` como está no banco.
struct TargetRow {
    id: i64,
    user_id: i64,
    kind: String,
    name: String,
    icon: Option<String>,
    target_value: f64,
    is_primary: bool,
    priority: i64,
    completed_at: Option<String>,
}

/// Resultado da alocação de um item ativo da fila (ver `allocate`).
#[derive(Debug, PartialEq)]
struct Allocation {
    allocated: f64,
    missing: f64,
    surplus: f64,
    cumulative_needed: f64,
}

fn to_cents(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

fn from_cents(c: i64) -> f64 {
    c as f64 / 100.0
}

/// Divide o saldo entre os itens ativos, já na ordem da fila (prioridade 1 primeiro).
/// Cada item recebe `clamp(saldo restante, 0, valor)` e o que recebeu sai do restante —
/// um item já coberto (meta batida) continua segurando o seu valor, só o excedente desce.
/// `cumulative_needed` = soma dos valores até o item (inclusive) − saldo (≤ 0 = coberto).
/// `surplus` (sobra) só existe no último item: o que sobra do saldo depois da fila inteira.
/// Em centavos inteiros, pra resíduo de float não virar "falta R$ 0,00".
fn allocate(saldo: f64, values: &[f64]) -> Vec<Allocation> {
    let saldo_c = to_cents(saldo);
    let mut available = saldo_c.max(0);
    let mut cumulative = 0i64;
    let last = values.len().saturating_sub(1);
    values
        .iter()
        .enumerate()
        .map(|(i, &value)| {
            let value_c = to_cents(value).max(0);
            let allocated = available.clamp(0, value_c);
            available -= allocated;
            cumulative += value_c;
            let surplus = if i == last { available } else { 0 };
            Allocation {
                allocated: from_cents(allocated),
                missing: from_cents(value_c - allocated),
                surplus: from_cents(surplus),
                cumulative_needed: from_cents(cumulative - saldo_c),
            }
        })
        .collect()
}

fn query_rows(conn: &Connection, user_id: i64) -> Result<Vec<TargetRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, user_id, kind, name, icon, target_value, is_primary, priority, completed_at
             FROM targets WHERE user_id = ?1 ORDER BY priority, id",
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
                priority: row.get(7)?,
                completed_at: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Todos os itens do perfil já alocados: primeiro os ativos na ordem da fila, depois
/// as compras concluídas (mais antigas primeiro), que ficam fora da fila.
fn compute_targets(conn: &Connection, user_id: i64) -> Result<Vec<Target>, String> {
    let saldo = db::current_saldo(conn, user_id)?;
    let (active, mut completed): (Vec<TargetRow>, Vec<TargetRow>) =
        query_rows(conn, user_id)?.into_iter().partition(|r| r.completed_at.is_none());
    completed.sort_by(|a, b| a.completed_at.cmp(&b.completed_at).then(a.id.cmp(&b.id)));

    let values: Vec<f64> = active.iter().map(|r| r.target_value).collect();
    let allocations = allocate(saldo, &values);

    let mut out = Vec::with_capacity(active.len() + completed.len());
    for (row, a) in active.into_iter().zip(allocations) {
        let pct = if row.target_value > 0.0 { (a.allocated / row.target_value * 100.0).clamp(0.0, 100.0) } else { 0.0 };
        let remaining = if a.missing > 0.0 { -a.missing } else { a.surplus };
        out.push(Target {
            id: row.id,
            user_id: row.user_id,
            kind: row.kind,
            name: row.name,
            icon: row.icon,
            target_value: row.target_value,
            current_saldo: saldo,
            priority: row.priority,
            allocated: a.allocated,
            pct,
            missing: a.missing,
            surplus: a.surplus,
            remaining,
            cumulative_needed: a.cumulative_needed,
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
            priority: row.priority,
            allocated: 0.0,
            pct: 100.0,
            missing: 0.0,
            surplus: 0.0,
            remaining: 0.0,
            cumulative_needed: 0.0,
            is_primary: false,
            completed_at: row.completed_at,
        });
    }
    Ok(out)
}

/// Metas e compras do perfil com a alocação por prioridade já calculada. A alocação
/// sempre considera a fila inteira (metas + compras); `kind` só filtra o resultado.
#[tauri::command]
pub fn list_targets(user_id: i64, kind: Option<String>, state: State<AppState>) -> Result<Vec<Target>, String> {
    let conn = state.db.lock().unwrap();
    let all = compute_targets(&conn, user_id)?;
    Ok(match kind {
        Some(k) => all.into_iter().filter(|t| t.kind == k).collect(),
        None => all,
    })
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

fn next_priority(conn: &Connection, user_id: i64) -> Result<i64, String> {
    conn.query_row("SELECT COALESCE(MAX(priority), 0) + 1 FROM targets WHERE user_id = ?1", params![user_id], |r| r.get(0))
        .map_err(|e| e.to_string())
}

/// Cria no fim da fila de prioridade do perfil.
fn insert_target(conn: &Connection, user_id: i64, kind: &str, name: &str, target_value: f64, icon: Option<String>) -> Result<i64, String> {
    if kind != "goal" && kind != "purchase" {
        return Err("Tipo de meta inválido".to_string());
    }
    let (name, icon) = validate_fields(name, target_value, icon)?;
    let priority = next_priority(conn, user_id)?;
    conn.execute(
        "INSERT INTO targets (user_id, kind, name, target_value, icon, priority) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![user_id, kind, name, target_value, icon, priority],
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
/// lançamento), tira a compra da fila e da principal (o Dashboard cai para a próxima
/// ativa). Reabrir devolve a compra para o **fim** da fila.
fn set_completed(conn: &mut Connection, id: i64, completed: bool) -> Result<(), String> {
    let (user_id, kind, completed_at): (i64, String, Option<String>) = conn
        .query_row("SELECT user_id, kind, completed_at FROM targets WHERE id = ?1", params![id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(|_| "Meta/compra não encontrada".to_string())?;
    if kind != "purchase" {
        return Err("Só compras podem ser concluídas".to_string());
    }
    if completed == completed_at.is_some() {
        return Ok(());
    }
    if completed {
        conn.execute(
            "UPDATE targets SET completed_at = datetime('now'), is_primary = 0, updated_at = datetime('now') WHERE id = ?1",
            params![id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let priority = next_priority(&tx, user_id)?;
        tx.execute(
            "UPDATE targets SET completed_at = NULL, priority = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![priority, id],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_target_completed(id: i64, completed: bool, state: State<AppState>) -> Result<(), String> {
    let mut conn = state.db.lock().unwrap();
    set_completed(&mut conn, id, completed)
}

/// `ordered_ids` precisa ser exatamente o conjunto de itens ativos (metas + compras
/// não concluídas) do perfil, sem repetir.
fn validate_order(active_ids: &[i64], ordered_ids: &[i64]) -> Result<(), String> {
    let expected: HashSet<i64> = active_ids.iter().copied().collect();
    let given: HashSet<i64> = ordered_ids.iter().copied().collect();
    if given.len() != ordered_ids.len() || given != expected {
        return Err("A lista de prioridades está desatualizada — recarregue a página.".to_string());
    }
    Ok(())
}

/// Grava a nova ordem da fila (prioridade 1..N na ordem recebida), numa transação.
/// Compras concluídas não entram e mantêm o valor que tinham.
fn reorder(conn: &mut Connection, user_id: i64, ordered_ids: &[i64]) -> Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let active_ids: Vec<i64> = {
        let mut stmt = tx
            .prepare("SELECT id FROM targets WHERE user_id = ?1 AND completed_at IS NULL")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![user_id], |r| r.get(0)).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
    };
    validate_order(&active_ids, ordered_ids)?;
    for (i, id) in ordered_ids.iter().enumerate() {
        tx.execute("UPDATE targets SET priority = ?1 WHERE id = ?2", params![i as i64 + 1, id])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reorder_targets(user_id: i64, ordered_ids: Vec<i64>, state: State<AppState>) -> Result<(), String> {
    let mut conn = state.db.lock().unwrap();
    reorder(&mut conn, user_id, &ordered_ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_connection;
    use std::path::PathBuf;

    fn alloc(allocated: f64, missing: f64, surplus: f64, cumulative_needed: f64) -> Allocation {
        Allocation { allocated, missing, surplus, cumulative_needed }
    }

    #[test]
    fn allocation_follows_queue_order() {
        // caixa 32.382,02: meta 50k na frente leva tudo, celular atrás fica com 0
        let r = allocate(32382.02, &[50000.0, 5000.0]);
        assert_eq!(r[0], alloc(32382.02, 17617.98, 0.0, 17617.98));
        assert_eq!(r[1], alloc(0.0, 5000.0, 0.0, 22617.98));
        // invertendo a fila, o celular fica coberto e a meta recebe o resto
        let r = allocate(32382.02, &[5000.0, 50000.0]);
        assert_eq!(r[0], alloc(5000.0, 0.0, 0.0, -27382.02));
        assert_eq!(r[1], alloc(27382.02, 22617.98, 0.0, 22617.98));
    }

    #[test]
    fn reached_item_holds_its_value_and_excess_flows_to_last() {
        let r = allocate(1000.0, &[300.0, 200.0, 100.0]);
        assert_eq!(r[0], alloc(300.0, 0.0, 0.0, -700.0));
        assert_eq!(r[1], alloc(200.0, 0.0, 0.0, -500.0));
        // sobra só no último item
        assert_eq!(r[2], alloc(100.0, 0.0, 400.0, -400.0));
    }

    #[test]
    fn non_positive_saldo_allocates_nothing() {
        let r = allocate(-50.0, &[100.0, 20.0]);
        assert_eq!(r[0], alloc(0.0, 100.0, 0.0, 150.0));
        assert_eq!(r[1], alloc(0.0, 20.0, 0.0, 170.0));
        let r = allocate(0.0, &[100.0]);
        assert_eq!(r[0], alloc(0.0, 100.0, 0.0, 100.0));
        assert!(allocate(10.0, &[]).is_empty());
    }

    #[test]
    fn allocation_has_no_float_residue() {
        let r = allocate(0.1 + 0.2, &[0.3]);
        assert_eq!(r[0], alloc(0.3, 0.0, 0.0, 0.0));
    }

    fn setup() -> Connection {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute("INSERT INTO users (name, base_balance) VALUES ('A', 1000), ('B', 0)", []).unwrap();
        conn
    }

    #[test]
    fn completed_purchases_are_skipped_and_reopen_goes_to_end() {
        let mut conn = setup();
        let goal = insert_target(&conn, 1, "goal", "Reserva", 600.0, None).unwrap();
        let phone = insert_target(&conn, 1, "purchase", "Celular", 300.0, Some("📱".into())).unwrap();
        let tv = insert_target(&conn, 1, "purchase", "TV", 500.0, None).unwrap();
        conn.execute("UPDATE targets SET is_primary = 1 WHERE id = ?1", params![phone]).unwrap();

        let t = compute_targets(&conn, 1).unwrap();
        assert_eq!(t.iter().map(|t| t.id).collect::<Vec<_>>(), vec![goal, phone, tv]);
        assert_eq!(t[2].allocated, 100.0);

        set_completed(&mut conn, phone, true).unwrap();
        let t = compute_targets(&conn, 1).unwrap();
        // concluída vai pro fim, fora da fila, 100%, e deixa de ser principal
        assert_eq!(t.iter().map(|t| t.id).collect::<Vec<_>>(), vec![goal, tv, phone]);
        assert_eq!(t[1].allocated, 400.0);
        assert_eq!(t[1].cumulative_needed, 100.0);
        assert!(t[2].completed_at.is_some() && !t[2].is_primary && t[2].pct == 100.0);
        assert!(set_completed(&mut conn, goal, true).is_err(), "meta não se conclui");

        set_completed(&mut conn, phone, false).unwrap();
        let t = compute_targets(&conn, 1).unwrap();
        assert_eq!(t.iter().map(|t| t.id).collect::<Vec<_>>(), vec![goal, tv, phone], "reaberta volta no fim da fila");
        assert!(t[2].completed_at.is_none());
    }

    #[test]
    fn create_appends_to_queue_and_validates() {
        let conn = setup();
        let a = insert_target(&conn, 1, "goal", " A ", 10.0, Some("  ".into())).unwrap();
        let b = insert_target(&conn, 1, "purchase", "B", 10.0, None).unwrap();
        insert_target(&conn, 2, "goal", "Outro perfil", 10.0, None).unwrap();
        let prio = |id: i64| -> i64 { conn.query_row("SELECT priority FROM targets WHERE id = ?1", params![id], |r| r.get(0)).unwrap() };
        assert_eq!((prio(a), prio(b)), (1, 2));
        let (name, icon): (String, Option<String>) =
            conn.query_row("SELECT name, icon FROM targets WHERE id = ?1", params![a], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((name.as_str(), icon), ("A", None));
        assert!(insert_target(&conn, 1, "x", "C", 10.0, None).is_err());
        assert!(insert_target(&conn, 1, "goal", " ", 10.0, None).is_err());
        assert!(insert_target(&conn, 1, "goal", "C", 0.0, None).is_err());
        assert!(insert_target(&conn, 1, "goal", "C", 1.0, Some("x".repeat(17))).is_err());
    }

    #[test]
    fn reorder_validates_exact_active_set() {
        assert!(validate_order(&[1, 2, 3], &[3, 1, 2]).is_ok());
        assert!(validate_order(&[1, 2, 3], &[1, 2]).is_err(), "faltando");
        assert!(validate_order(&[1, 2, 3], &[1, 2, 3, 4]).is_err(), "sobrando");
        assert!(validate_order(&[1, 2, 3], &[1, 2, 2, 3]).is_err(), "repetido");
        assert!(validate_order(&[1, 2], &[1, 9]).is_err(), "id de fora");

        let mut conn = setup();
        let a = insert_target(&conn, 1, "goal", "A", 10.0, None).unwrap();
        let b = insert_target(&conn, 1, "purchase", "B", 10.0, None).unwrap();
        let c = insert_target(&conn, 1, "purchase", "C", 10.0, None).unwrap();
        let other = insert_target(&conn, 2, "goal", "X", 10.0, None).unwrap();
        set_completed(&mut conn, c, true).unwrap();
        // concluída não entra; id de outro perfil é rejeitado e nada muda
        assert!(reorder(&mut conn, 1, &[b, a, c]).is_err());
        assert!(reorder(&mut conn, 1, &[b, other]).is_err());
        reorder(&mut conn, 1, &[b, a]).unwrap();
        let ids: Vec<i64> = compute_targets(&conn, 1).unwrap().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![b, a, c]);
    }
}
