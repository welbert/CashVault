//! Rendimento do caixa: configuração da regra por perfil (`yield_settings`) e o
//! status do rendimento do mês corrente/anterior pro card "Saldo em caixa".
//! Modelo de cálculo em `yield_model.rs`; busca da taxa CDI em `cdi_fetch.rs`.

use crate::cdi_fetch;
use crate::commands::logging::append_log;
use crate::db;
use crate::models::{YieldLaunch, YieldMonthStatus, YieldSettings, YieldStatus};
use crate::yield_model::{self, is_business_day, Movement, RateTable, YieldRule};
use crate::AppState;
use chrono::{Datelike, Duration, Local, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, State};

const MAX_GRACE_DAYS: i64 = 3650;
const MAX_CDI_PCT: f64 = 1000.0;
/// Mesma janela (from, to) não é buscada de novo antes disso — evita martelar a API
/// a cada recarga do Dashboard quando o dado do dia ainda não foi publicado.
const FETCH_RETRY_SECS: u64 = 15 * 60;

static LAST_FETCH_ATTEMPT: Mutex<Option<(NaiveDate, NaiveDate, Instant)>> = Mutex::new(None);

pub(crate) fn load_settings(conn: &Connection, user_id: i64) -> Result<YieldSettings, String> {
    let row = conn
        .query_row(
            "SELECT enabled, cdi_pct, grace_days, retroactive, tag_id FROM yield_settings WHERE user_id = ?1",
            params![user_id],
            |row| {
                Ok(YieldSettings {
                    enabled: row.get(0)?,
                    cdi_pct: row.get(1)?,
                    grace_days: row.get(2)?,
                    retroactive: row.get(3)?,
                    tag_id: row.get(4)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(row.unwrap_or(YieldSettings { enabled: false, cdi_pct: 100.0, grace_days: 30, retroactive: true, tag_id: None }))
}

#[tauri::command]
pub fn get_yield_settings(user_id: i64, state: State<AppState>) -> Result<YieldSettings, String> {
    let conn = state.db.lock().unwrap();
    load_settings(&conn, user_id)
}

#[tauri::command]
pub fn save_yield_settings(
    user_id: i64,
    enabled: bool,
    cdi_pct: f64,
    grace_days: i64,
    retroactive: bool,
    tag_id: Option<i64>,
    state: State<AppState>,
) -> Result<(), String> {
    if !(cdi_pct > 0.0 && cdi_pct <= MAX_CDI_PCT) {
        return Err(format!("% do CDI deve estar entre 0 e {MAX_CDI_PCT}"));
    }
    if !(0..=MAX_GRACE_DAYS).contains(&grace_days) {
        return Err(format!("Carência deve estar entre 0 e {MAX_GRACE_DAYS} dias"));
    }
    let conn = state.db.lock().unwrap();
    if let Some(tag) = tag_id {
        conn.query_row("SELECT 1 FROM tags WHERE id = ?1 AND user_id = ?2", params![tag, user_id], |_| Ok(()))
            .map_err(|_| "Tag não encontrada neste perfil".to_string())?;
    }
    conn.execute(
        "INSERT INTO yield_settings (user_id, enabled, cdi_pct, grace_days, retroactive, tag_id, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, datetime('now'))
         ON CONFLICT(user_id) DO UPDATE SET enabled = excluded.enabled, cdi_pct = excluded.cdi_pct,
             grace_days = excluded.grace_days, retroactive = excluded.retroactive, tag_id = excluded.tag_id,
             updated_at = excluded.updated_at",
        params![user_id, enabled, cdi_pct, grace_days, retroactive, tag_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn month_start(year: i32, month: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, 1).expect("data válida")
}

fn month_last_day(year: i32, month: u32) -> NaiveDate {
    NaiveDate::parse_from_str(&db::month_end_date(year as i64, month as i64), "%Y-%m-%d").expect("data válida")
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Rendimento "lançado" no mês = existe uma entrada com a tag configurada no mês
/// (status derivado, mesmo padrão das contas). Havendo mais de uma, vale a mais recente.
fn find_launch(conn: &Connection, user_id: i64, tag_id: i64, year: i32, month: u32) -> Result<Option<YieldLaunch>, String> {
    conn.query_row(
        "SELECT t.id, t.name, t.date, t.amount FROM transactions t
         JOIN transaction_tags tt ON tt.transaction_id = t.id
         WHERE t.user_id = ?1 AND tt.tag_id = ?2 AND t.type = 'in' AND t.date >= ?3 AND t.date <= ?4
         ORDER BY t.id DESC LIMIT 1",
        params![
            user_id,
            tag_id,
            month_start(year, month).format("%Y-%m-%d").to_string(),
            month_last_day(year, month).format("%Y-%m-%d").to_string()
        ],
        |row| Ok(YieldLaunch { transaction_id: row.get(0)?, name: row.get(1)?, date: row.get(2)?, amount: row.get(3)? }),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Trecho de [accrual_start, today] que ainda falta no cache, ou None se não há
/// nada publicável faltando (a taxa do dia D só sai em D+1).
fn missing_range(conn: &Connection, accrual_start: NaiveDate, today: NaiveDate) -> Result<Option<(NaiveDate, NaiveDate)>, String> {
    let (min, max): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT MIN(date), MAX(date) FROM cdi_rates WHERE date >= ?1 AND date <= ?2",
            params![accrual_start.format("%Y-%m-%d").to_string(), today.format("%Y-%m-%d").to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let (min, max) = (min.as_deref().and_then(parse_date), max.as_deref().and_then(parse_date));
    let from = match (min, max) {
        // buraco no começo (cache só tinha a parte recente) → busca a janela inteira
        (Some(mn), Some(_)) if mn > accrual_start + Duration::days(7) => accrual_start,
        (_, Some(mx)) => mx + Duration::days(1),
        _ => accrual_start,
    };
    // a API recusa janelas de mais de 10 anos
    let from = from.max(today - Duration::days(MAX_GRACE_DAYS - 60));
    let last_published = today - Duration::days(1);
    let mut d = from;
    while d <= last_published {
        if is_business_day(d) {
            return Ok(Some((from, today)));
        }
        d += Duration::days(1);
    }
    Ok(None)
}

fn should_attempt_fetch(from: NaiveDate, to: NaiveDate) -> bool {
    let mut last = LAST_FETCH_ATTEMPT.lock().unwrap();
    if let Some((f, t, at)) = *last {
        if f == from && t == to && at.elapsed().as_secs() < FETCH_RETRY_SECS {
            return false;
        }
    }
    *last = Some((from, to, Instant::now()));
    true
}

fn load_rates(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<RateTable, String> {
    let mut known = BTreeMap::new();
    let mut stmt = conn
        .prepare("SELECT date, rate FROM cdi_rates WHERE date >= ?1 AND date <= ?2")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![from.format("%Y-%m-%d").to_string(), to.format("%Y-%m-%d").to_string()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (date, rate) = row.map_err(|e| e.to_string())?;
        if let Some(d) = parse_date(&date) {
            known.insert(d, rate);
        }
    }
    // Cache sem nada na janela (offline desde antes dela): a última taxa conhecida
    // de qualquer época serve de estimativa pros dias úteis da janela.
    if known.is_empty() {
        let last: Option<(String, f64)> = conn
            .query_row(
                "SELECT date, rate FROM cdi_rates WHERE date <= ?1 ORDER BY date DESC LIMIT 1",
                params![to.format("%Y-%m-%d").to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some((date, rate)) = last {
            if let Some(d) = parse_date(&date) {
                known.insert(d, rate);
            }
        }
    }
    Ok(RateTable::new(known))
}

fn load_movements(conn: &Connection, user_id: i64, until: NaiveDate) -> Result<(f64, Vec<Movement>), String> {
    let base: f64 = conn
        .query_row("SELECT base_balance FROM users WHERE id = ?1", params![user_id], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT date, type, amount FROM transactions WHERE user_id = ?1 AND date <= ?2")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id, until.format("%Y-%m-%d").to_string()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, f64>(2)?))
        })
        .map_err(|e| e.to_string())?;
    let mut moves = Vec::new();
    for row in rows {
        let (date, kind, amount) = row.map_err(|e| e.to_string())?;
        if let Some(d) = parse_date(&date) {
            moves.push(Movement { date: d, inflow: kind == "in", amount });
        }
    }
    Ok((base, moves))
}

fn inactive(settings: &YieldSettings) -> YieldStatus {
    YieldStatus {
        active: false,
        tag_id: settings.tag_id,
        rates_available: false,
        fetch_failed: false,
        current: None,
        previous: None,
    }
}

/// Tag da regra se ela está ativa (ligada e com tag), senão None.
fn active_tag(settings: &YieldSettings) -> Option<i64> {
    settings.tag_id.filter(|_| settings.enabled)
}

fn is_dismissed(conn: &Connection, user_id: i64, year: i32, month: u32) -> Result<bool, String> {
    conn.query_row(
        "SELECT 1 FROM yield_dismissals WHERE user_id = ?1 AND year = ?2 AND month = ?3",
        params![user_id, year, month],
        |_| Ok(()),
    )
    .optional()
    .map(|r| r.is_some())
    .map_err(|e| e.to_string())
}

/// O mês anterior ainda é "oferecido" no banner: não lançado e não dispensado.
fn previous_open(conn: &Connection, user_id: i64, tag_id: i64, py: i32, pm: u32) -> Result<bool, String> {
    Ok(find_launch(conn, user_id, tag_id, py, pm)?.is_none() && !is_dismissed(conn, user_id, py, pm)?)
}

fn accrual_start_for(conn: &Connection, user_id: i64, tag_id: i64, settings: &YieldSettings, today: NaiveDate) -> Result<NaiveDate, String> {
    let (py, pm) = db::prev_year_month(today.year() as i64, today.month() as i64);
    // só precisa de taxa a partir de (início do mês mais antigo avaliado − carência)
    let earliest = if previous_open(conn, user_id, tag_id, py as i32, pm as u32)? {
        month_start(py as i32, pm as u32)
    } else {
        month_start(today.year(), today.month())
    };
    Ok(earliest - Duration::days(settings.grace_days.max(0)))
}

/// Janela de taxas CDI a buscar na internet, ou None (regra inativa ou cache em dia).
fn plan_fetch(conn: &Connection, user_id: i64, today: NaiveDate) -> Result<Option<(NaiveDate, NaiveDate)>, String> {
    let settings = load_settings(conn, user_id)?;
    let Some(tag_id) = active_tag(&settings) else {
        return Ok(None);
    };
    let accrual_start = accrual_start_for(conn, user_id, tag_id, &settings, today)?;
    missing_range(conn, accrual_start, today)
}

/// Calcula o status com o que já está no banco/cache (sem rede). Separado do
/// comando pra ser testável com uma data fixa.
fn build_status(conn: &Connection, user_id: i64, today: NaiveDate, fetch_failed: bool) -> Result<YieldStatus, String> {
    let (cy, cm) = (today.year(), today.month());
    let (py, pm) = db::prev_year_month(cy as i64, cm as i64);
    let (py, pm) = (py as i32, pm as u32);

    let settings = load_settings(conn, user_id)?;
    let Some(tag_id) = active_tag(&settings) else {
        return Ok(inactive(&settings));
    };
    let current_launch = find_launch(conn, user_id, tag_id, cy, cm)?;
    let previous_open = previous_open(conn, user_id, tag_id, py, pm)?;
    let accrual_start = accrual_start_for(conn, user_id, tag_id, &settings, today)?;
    let rates = load_rates(conn, accrual_start - Duration::days(15), today)?;
    let (base, moves) = load_movements(conn, user_id, today)?;

    let rule = YieldRule { cdi_pct: settings.cdi_pct, grace_days: settings.grace_days, retroactive: settings.retroactive };
    let sim = yield_model::simulate(base, &moves, &rates, rule, accrual_start, today);
    let rates_available = !rates.known.is_empty();

    let current_last = month_last_day(cy, cm);
    let current = YieldMonthStatus {
        year: cy as i64,
        month: cm as i64,
        last_day: current_last.format("%Y-%m-%d").to_string(),
        recognized: yield_model::round2(sim.recognized(cy, cm)),
        pending: yield_model::round2(sim.pending_at_end),
        estimated: sim.is_estimated(cy, cm),
        as_of: today.format("%Y-%m-%d").to_string(),
        can_confirm: today == current_last,
        launched: current_launch,
    };

    let previous_last = month_last_day(py, pm);
    let previous_recognized = yield_model::round2(sim.recognized(py, pm));
    // Sem nenhuma taxa CDI (primeiro uso offline) não há estimativa, mas o mês anterior
    // continua oferecido pra lançar o valor real à mão — se havia saldo pra render.
    let had_balance = || {
        let until = moves.iter().filter(|m| m.date <= previous_last);
        base + until.map(|m| if m.inflow { m.amount } else { -m.amount }).sum::<f64>() > 0.005
    };
    let offer_previous = previous_open && (previous_recognized > 0.0 || (!rates_available && had_balance()));
    let previous = offer_previous.then(|| YieldMonthStatus {
        year: py as i64,
        month: pm as i64,
        last_day: previous_last.format("%Y-%m-%d").to_string(),
        recognized: previous_recognized,
        pending: 0.0,
        estimated: sim.is_estimated(py, pm),
        as_of: previous_last.format("%Y-%m-%d").to_string(),
        can_confirm: true,
        launched: None,
    });

    Ok(YieldStatus { active: true, tag_id: Some(tag_id), rates_available, fetch_failed, current: Some(current), previous })
}

/// Status do rendimento do mês corrente REAL (e do anterior, se ainda não lançado
/// nem dispensado), independente do mês selecionado no Dashboard.
///
/// Async de propósito: lê o que precisa e solta o mutex do banco, busca as taxas
/// CDI que faltam numa thread de bloqueio (`spawn_blocking`), grava no cache e só
/// então calcula. Falha de rede nunca vira erro — usa o cache e marca `fetch_failed`.
#[tauri::command]
pub async fn get_yield_status(app: AppHandle, user_id: i64, state: State<'_, AppState>) -> Result<YieldStatus, String> {
    let today = Local::now().date_naive();

    // 1) leitura com o lock, solto antes de qualquer rede
    let fetch = {
        let conn = state.db.lock().unwrap();
        plan_fetch(&conn, user_id, today)?
    };

    // 2) rede sem lock
    let mut fetch_failed = false;
    if let Some((from, to)) = fetch.filter(|(f, t)| should_attempt_fetch(*f, *t)) {
        match tauri::async_runtime::spawn_blocking(move || cdi_fetch::fetch_cdi(from, to)).await {
            Ok(Ok(points)) => {
                let mut conn = state.db.lock().unwrap();
                let tx = conn.transaction().map_err(|e| e.to_string())?;
                for (date, rate) in &points {
                    tx.execute(
                        "INSERT OR REPLACE INTO cdi_rates (date, rate) VALUES (?1, ?2)",
                        params![date.format("%Y-%m-%d").to_string(), rate],
                    )
                    .map_err(|e| e.to_string())?;
                }
                tx.commit().map_err(|e| e.to_string())?;
            }
            Ok(Err(e)) => {
                fetch_failed = true;
                append_log(&app, "warn", &format!("falha ao buscar taxa CDI ({from} a {to}): {e}"));
            }
            Err(e) => {
                fetch_failed = true;
                append_log(&app, "error", &format!("tarefa de busca da taxa CDI falhou: {e}"));
            }
        }
    }

    // 3) cálculo (relê lançamentos/dispensas: algo pode ter mudado durante a busca)
    let conn = state.db.lock().unwrap();
    build_status(&conn, user_id, today, fetch_failed)
}

const MONTH_ABBR: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];

fn check_year_month(year: i32, month: u32) -> Result<(), String> {
    if !(1..=12).contains(&month) || !(1900..=9999).contains(&year) {
        return Err("Mês inválido".to_string());
    }
    Ok(())
}

/// Lança o rendimento de um mês: cria a entrada `in` com a tag da regra, datada no
/// último dia do mês. Tudo numa transação do banco e sob o lock do chamador, então
/// dois cliques (ou o status desatualizado na tela) nunca geram duas entradas.
fn confirm_yield_in(conn: &mut Connection, user_id: i64, year: i32, month: u32, amount: f64, today: NaiveDate) -> Result<i64, String> {
    check_year_month(year, month)?;
    let cents = (amount * 100.0).round();
    if !(cents > 0.0 && cents.is_finite()) {
        return Err("Valor do rendimento deve ser maior que zero".to_string());
    }
    let last = month_last_day(year, month);
    if (year, month) > (today.year(), today.month()) {
        return Err("Não dá pra lançar o rendimento de um mês futuro".to_string());
    }
    if (year, month) == (today.year(), today.month()) && today != last {
        return Err(format!("O rendimento do mês só pode ser lançado no último dia ({})", last.format("%d/%m/%Y")));
    }
    let settings = load_settings(conn, user_id)?;
    let tag_id = active_tag(&settings).ok_or_else(|| "Rendimento do caixa desativado ou sem tag configurada".to_string())?;

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if find_launch(&tx, user_id, tag_id, year, month)?.is_some() {
        return Err(format!("O rendimento de {}/{year} já foi lançado", MONTH_ABBR[month as usize - 1]));
    }
    tx.execute(
        "INSERT INTO transactions (user_id, type, name, date, amount) VALUES (?1, 'in', ?2, ?3, ?4)",
        params![
            user_id,
            format!("Rendimento {}/{year}", MONTH_ABBR[month as usize - 1]),
            last.format("%Y-%m-%d").to_string(),
            cents / 100.0
        ],
    )
    .map_err(|e| e.to_string())?;
    let id = tx.last_insert_rowid();
    tx.execute("INSERT INTO transaction_tags (transaction_id, tag_id) VALUES (?1, ?2)", params![id, tag_id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(id)
}

/// Confirma (ou ajusta) o rendimento do mês: rejeita se o mês já tem lançamento
/// com a tag. Devolve o id da entrada criada.
#[tauri::command]
pub fn confirm_yield(user_id: i64, year: i32, month: u32, amount: f64, state: State<AppState>) -> Result<i64, String> {
    let mut conn = state.db.lock().unwrap();
    confirm_yield_in(&mut conn, user_id, year, month, amount, Local::now().date_naive())
}

fn dismiss_yield_month_in(conn: &Connection, user_id: i64, year: i32, month: u32) -> Result<(), String> {
    check_year_month(year, month)?;
    conn.execute(
        "INSERT OR IGNORE INTO yield_dismissals (user_id, year, month) VALUES (?1, ?2, ?3)",
        params![user_id, year, month],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// "Dispensar" no banner do mês anterior: o mês deixa de ser oferecido pra
/// confirmação. Não cria lançamento nenhum.
#[tauri::command]
pub fn dismiss_yield_month(user_id: i64, year: i32, month: u32, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    dismiss_yield_month_in(&conn, user_id, year, month)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn d(s: &str) -> NaiveDate {
        parse_date(s).unwrap()
    }

    /// Perfil com R$ 10.000 parados desde jan/2026, regra ativa (tag 1) e taxa CDI
    /// em todos os dias de out a dez/2026.
    fn setup() -> Connection {
        let conn = db::open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute("INSERT INTO users (name, base_balance) VALUES ('A', 0)", []).unwrap();
        conn.execute("INSERT INTO tags (user_id, name) VALUES (1, 'Rendimento')", []).unwrap();
        conn.execute(
            "INSERT INTO yield_settings (user_id, enabled, cdi_pct, grace_days, retroactive, tag_id) VALUES (1, 1, 100, 30, 1, 1)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO transactions (user_id, type, name, date, amount) VALUES (1, 'in', 'Depósito', '2026-01-05', 10000)", [])
            .unwrap();
        let mut day = d("2026-10-01");
        while day <= d("2026-12-31") {
            conn.execute("INSERT INTO cdi_rates (date, rate) VALUES (?1, 0.04)", params![day.format("%Y-%m-%d").to_string()]).unwrap();
            day += Duration::days(1);
        }
        conn
    }

    fn count_yield_entries(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM transaction_tags WHERE tag_id = 1", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn confirm_yield_rejects_second_launch() {
        let mut conn = setup();
        let today = d("2026-12-16");
        let id = confirm_yield_in(&mut conn, 1, 2026, 11, 80.123, today).unwrap();
        let (name, date, amount): (String, String, f64) = conn
            .query_row("SELECT name, date, amount FROM transactions WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        assert_eq!((name.as_str(), date.as_str(), amount), ("Rendimento nov/2026", "2026-11-30", 80.12));

        let err = confirm_yield_in(&mut conn, 1, 2026, 11, 80.12, today).unwrap_err();
        assert!(err.contains("já foi lançado"), "{err}");
        assert_eq!(count_yield_entries(&conn), 1);

        // um lançamento manual com a tag (pela tela de Movimentações) também conta
        conn.execute("INSERT INTO transactions (user_id, type, name, date, amount) VALUES (1, 'in', 'Manual', '2026-10-15', 5)", []).unwrap();
        let manual = conn.last_insert_rowid();
        conn.execute("INSERT INTO transaction_tags (transaction_id, tag_id) VALUES (?1, 1)", params![manual]).unwrap();
        assert!(confirm_yield_in(&mut conn, 1, 2026, 10, 10.0, today).is_err());
    }

    #[test]
    fn confirm_yield_validates() {
        let mut conn = setup();
        let today = d("2026-12-16");
        assert!(confirm_yield_in(&mut conn, 1, 2026, 11, 0.0, today).is_err());
        assert!(confirm_yield_in(&mut conn, 1, 2026, 11, 0.004, today).is_err());
        assert!(confirm_yield_in(&mut conn, 1, 2026, 13, 10.0, today).is_err());
        // mês corrente só no último dia; mês futuro nunca
        assert!(confirm_yield_in(&mut conn, 1, 2026, 12, 10.0, today).is_err());
        assert!(confirm_yield_in(&mut conn, 1, 2027, 1, 10.0, d("2026-12-31")).is_err());
        assert!(confirm_yield_in(&mut conn, 1, 2026, 12, 10.0, d("2026-12-31")).is_ok());
        // regra desligada
        conn.execute("UPDATE yield_settings SET enabled = 0", []).unwrap();
        assert!(confirm_yield_in(&mut conn, 1, 2026, 11, 10.0, today).is_err());
        assert_eq!(count_yield_entries(&conn), 1);
    }

    #[test]
    fn dismissal_hides_previous_month() {
        let conn = setup();
        let today = d("2026-12-16");
        let status = build_status(&conn, 1, today, false).unwrap();
        let prev = status.previous.expect("novembro oferecido");
        assert_eq!((prev.year, prev.month), (2026, 11));
        assert!(prev.recognized > 0.0);

        dismiss_yield_month_in(&conn, 1, 2026, 11).unwrap();
        dismiss_yield_month_in(&conn, 1, 2026, 11).unwrap(); // idempotente
        let status = build_status(&conn, 1, today, false).unwrap();
        assert!(status.previous.is_none());
        assert!(status.current.is_some());
    }

    #[test]
    fn previous_offered_without_rates_for_manual_entry() {
        let conn = setup();
        conn.execute("DELETE FROM cdi_rates", []).unwrap();
        let status = build_status(&conn, 1, d("2026-12-16"), true).unwrap();
        assert!(!status.rates_available);
        let prev = status.previous.expect("mês anterior oferecido pra lançar à mão");
        assert_eq!(prev.recognized, 0.0);

        // sem saldo nenhum não há o que render: nada oferecido
        conn.execute("DELETE FROM transactions", []).unwrap();
        assert!(build_status(&conn, 1, d("2026-12-16"), true).unwrap().previous.is_none());
    }
}
