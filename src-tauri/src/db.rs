use rusqlite::{params, Connection};
use std::path::PathBuf;

pub fn open_connection(db_path: PathBuf) -> rusqlite::Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    migrate_db(&conn);
    Ok(conn)
}

fn init_db(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS users (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            name            TEXT    NOT NULL,
            password_hash   TEXT    NULL,
            password_salt   BLOB    NULL,
            base_balance    REAL    NOT NULL DEFAULT 0,
            created_at      TEXT    NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS bills (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            name            TEXT    NOT NULL,
            frequency       TEXT    NOT NULL CHECK(frequency IN ('monthly','yearly')),
            due_month       INTEGER NULL,
            estimated_value REAL    NOT NULL,
            created_at      TEXT    NOT NULL DEFAULT (datetime('now')),
            updated_at      TEXT    NOT NULL DEFAULT (datetime('now')),
            CHECK (
                (frequency = 'monthly' AND due_month IS NULL)
                OR (frequency = 'yearly' AND due_month BETWEEN 1 AND 12)
            )
        );
        CREATE INDEX IF NOT EXISTS idx_bills_user ON bills(user_id);

        CREATE TABLE IF NOT EXISTS transactions (
            id                    INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id               INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            type                  TEXT    NOT NULL CHECK(type IN ('in','out')),
            name                  TEXT    NOT NULL,
            date                  TEXT    NOT NULL,
            amount                REAL    NOT NULL,
            installment_group_id  INTEGER NULL REFERENCES transactions(id),
            installment_index     INTEGER NULL,
            installment_count     INTEGER NULL,
            bill_id               INTEGER NULL REFERENCES bills(id) ON DELETE SET NULL,
            bill_year             INTEGER NULL,
            bill_month            INTEGER NULL,
            -- Item de fatura (ver tabela `invoices`). invoice_installment_* é só um RÓTULO
            -- k/n digitado pelo usuário (ambos nulos ou ambos preenchidos, validado em
            -- commands/invoices.rs) — não tem relação com installment_group_*, que gera N lançamentos.
            invoice_id                INTEGER NULL REFERENCES invoices(id) ON DELETE CASCADE,
            invoice_installment_index INTEGER NULL,
            invoice_installment_count INTEGER NULL,
            is_fixed                  INTEGER NOT NULL DEFAULT 0,
            created_at            TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at            TEXT NOT NULL DEFAULT (datetime('now')),
            CHECK (
                (installment_group_id IS NULL AND installment_index IS NULL AND installment_count IS NULL)
                OR (installment_group_id IS NOT NULL AND installment_index IS NOT NULL AND installment_count IS NOT NULL)
            )
        );
        CREATE INDEX IF NOT EXISTS idx_transactions_user_date ON transactions(user_id, date);
        CREATE INDEX IF NOT EXISTS idx_transactions_group ON transactions(installment_group_id);

        CREATE TABLE IF NOT EXISTS targets (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id       INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            kind          TEXT    NOT NULL CHECK(kind IN ('goal','purchase')),
            name          TEXT    NOT NULL,
            target_value  REAL    NOT NULL,
            is_primary    INTEGER NOT NULL DEFAULT 0,
            created_at    TEXT    NOT NULL DEFAULT (datetime('now')),
            updated_at    TEXT    NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS idx_targets_user_kind ON targets(user_id, kind);

        -- Cartões de crédito. Sem UI de cartões ainda: todo perfil tem um cartão padrão
        -- (Cartão principal, o de menor id — ver `ensure_default_card`).
        CREATE TABLE IF NOT EXISTS cards (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            name       TEXT    NOT NULL,
            created_at TEXT    NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS idx_cards_user ON cards(user_id);

        -- Fatura de cartão: cabeçalho (nome, data de pagamento, total). Os itens são
        -- transações 'out' reais com transactions.invoice_id apontando pra cá.
        CREATE TABLE IF NOT EXISTS invoices (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            card_id    INTEGER NOT NULL REFERENCES cards(id),
            name       TEXT    NOT NULL,
            date       TEXT    NOT NULL,
            total      REAL    NOT NULL,
            created_at TEXT    NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT    NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS idx_invoices_card_date ON invoices(card_id, date);

        -- Rascunho da fatura em edição, um por cartão. `payload` é JSON opaco pro
        -- backend (formato definido pelo frontend, src/lib/invoice.ts).
        CREATE TABLE IF NOT EXISTS invoice_drafts (
            card_id    INTEGER PRIMARY KEY REFERENCES cards(id) ON DELETE CASCADE,
            payload    TEXT    NOT NULL,
            updated_at TEXT    NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS config (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS tags (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            name       TEXT    NOT NULL,
            created_at TEXT    NOT NULL DEFAULT (datetime('now'))
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_tags_user_name ON tags(user_id, name);

        CREATE TABLE IF NOT EXISTS transaction_tags (
            transaction_id INTEGER NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
            tag_id         INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
            PRIMARY KEY (transaction_id, tag_id)
        );
        CREATE INDEX IF NOT EXISTS idx_transaction_tags_tag ON transaction_tags(tag_id);

        -- `size` sem CHECK de propósito: o vocabulário de tamanhos (ex: '1x1'..'6x3')
        -- é decisão de catálogo (src/components/dashboard-cards/catalog.ts), não de
        -- schema — já mudou várias vezes: travar no banco custaria uma migração a cada vez.
        CREATE TABLE IF NOT EXISTS dashboard_layout (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            card_key   TEXT    NOT NULL,
            x          INTEGER NOT NULL,
            y          INTEGER NOT NULL,
            size       TEXT    NOT NULL,
            visible    INTEGER NOT NULL DEFAULT 1,
            UNIQUE(user_id, card_key)
        );

        -- Regra de rendimento do caixa, uma linha por perfil (sem linha = defaults,
        -- desativado). Genérica: % do CDI, carência por depósito em dias corridos,
        -- retroativo ou não, e a tag que marca a entrada de rendimento confirmada.
        CREATE TABLE IF NOT EXISTS yield_settings (
            user_id     INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
            enabled     INTEGER NOT NULL DEFAULT 0,
            cdi_pct     REAL    NOT NULL DEFAULT 100,
            grace_days  INTEGER NOT NULL DEFAULT 30,
            retroactive INTEGER NOT NULL DEFAULT 1,
            tag_id      INTEGER NULL REFERENCES tags(id) ON DELETE SET NULL,
            updated_at  TEXT    NOT NULL DEFAULT (datetime('now'))
        );

        -- Cache global da taxa CDI diária (série 12 do SGS/Banco Central, % ao dia
        -- útil). Só dias úteis aparecem.
        CREATE TABLE IF NOT EXISTS cdi_rates (
            date TEXT PRIMARY KEY,
            rate REAL NOT NULL
        );
        -- Mês anterior cujo rendimento o usuário dispensou (Dispensar no banner do
        -- card Saldo em caixa): get_yield_status não volta a oferecê-lo. Só esconde o
        -- banner — um lançamento com a tag no mês continua contando como lançado.
        CREATE TABLE IF NOT EXISTS yield_dismissals (
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            year    INTEGER NOT NULL,
            month   INTEGER NOT NULL,
            PRIMARY KEY (user_id, year, month)
        );",
    )
}

pub const DEFAULT_TAGS: &[&str] = &[
    "Lazer",
    "Viagem",
    "Alimentação",
    "Transporte",
    "Saúde",
    "Moradia",
    "Assinaturas",
    "Educação",
];

pub fn seed_default_tags(conn: &Connection, user_id: i64) -> Result<(), String> {
    for name in DEFAULT_TAGS {
        conn.execute("INSERT OR IGNORE INTO tags (user_id, name) VALUES (?1, ?2)", params![user_id, name])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub const DEFAULT_CARD_NAME: &str = "Cartão principal";

/// Garante que o perfil tenha o cartão padrão e devolve o id dele (o cartão de
/// menor id do perfil). Chamado ao criar perfil e pelo comando `get_default_card`.
pub fn ensure_default_card(conn: &Connection, user_id: i64) -> Result<i64, String> {
    let existing: Option<i64> = conn
        .query_row("SELECT MIN(id) FROM cards WHERE user_id = ?1", params![user_id], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if let Some(id) = existing {
        return Ok(id);
    }
    conn.execute("INSERT INTO cards (user_id, name) VALUES (?1, ?2)", params![user_id, DEFAULT_CARD_NAME])
        .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

/// (card_key, x, y, size) do layout padrão do Dashboard — ver decisão 14 de
/// dashboard-customizavel-plano.md. Não tenta reproduzir pixel a pixel o
/// layout assimétrico antigo, só usa os tamanhos do grid 6 colunas em ordem de leitura.
/// Donut/pizza (meta, compra, tag) são estreitos-e-altos ("2x2"); fluxo de caixa
/// é largura cheia ("6x2"); o resto é compacto ("2x1").
pub const DEFAULT_DASHBOARD_LAYOUT: &[(&str, i64, i64, &str)] = &[
    ("lucro_mes", 0, 0, "2x1"),
    ("variacao_mensal", 2, 0, "2x1"),
    ("saldo_caixa", 4, 0, "2x1"),
    ("resumo_mes", 0, 1, "2x1"),
    ("media_mensal", 0, 2, "2x1"),
    ("meta_principal", 2, 1, "2x2"),
    ("compra_principal", 4, 1, "2x2"),
    ("fluxo_caixa", 0, 3, "6x2"),
    ("entradas_por_tag", 0, 5, "2x2"),
    ("saidas_por_tag", 2, 5, "2x2"),
    ("movimento_mes", 4, 5, "2x2"),
];

pub fn seed_default_dashboard_layout(conn: &Connection, user_id: i64) -> Result<(), String> {
    for (card_key, x, y, size) in DEFAULT_DASHBOARD_LAYOUT {
        conn.execute(
            "INSERT OR IGNORE INTO dashboard_layout (user_id, card_key, x, y, size) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![user_id, card_key, x, y, size],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn migrate_db(conn: &Connection) {
    // Seguro rodar a cada início — SQLite retorna erro se a coluna/tabela já existe, que é ignorado.
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS bills (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id         INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            name            TEXT    NOT NULL,
            frequency       TEXT    NOT NULL CHECK(frequency IN ('monthly','yearly')),
            due_month       INTEGER NULL,
            estimated_value REAL    NOT NULL,
            created_at      TEXT    NOT NULL DEFAULT (datetime('now')),
            updated_at      TEXT    NOT NULL DEFAULT (datetime('now')),
            CHECK (
                (frequency = 'monthly' AND due_month IS NULL)
                OR (frequency = 'yearly' AND due_month BETWEEN 1 AND 12)
            )
        );
        CREATE INDEX IF NOT EXISTS idx_bills_user ON bills(user_id);",
    );
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN bill_id INTEGER REFERENCES bills(id) ON DELETE SET NULL", []);
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN bill_year INTEGER", []);
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN bill_month INTEGER", []);
    let _ = conn.execute("CREATE INDEX IF NOT EXISTS idx_transactions_bill ON transactions(bill_id, bill_year, bill_month)", []);
    let _ = conn.execute("ALTER TABLE targets ADD COLUMN is_primary INTEGER NOT NULL DEFAULT 0", []);
    // Índice parcial: no máximo 1 meta/compra principal por (perfil, tipo). Só pode
    // viver aqui (não em init_db) — pra quem já tinha `targets` sem a coluna acima,
    // o ALTER roda antes na mesma chamada, então a coluna já existe quando isto roda.
    let _ = conn.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_targets_primary ON targets(user_id, kind) WHERE is_primary = 1",
        [],
    );
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS dashboard_layout (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            card_key   TEXT    NOT NULL,
            x          INTEGER NOT NULL,
            y          INTEGER NOT NULL,
            size       TEXT    NOT NULL,
            visible    INTEGER NOT NULL DEFAULT 1,
            UNIQUE(user_id, card_key)
        );",
    );
    migrate_dashboard_layout_drop_size_check(conn);
    // Correção pontual: perfis que semearam "Meta/Compra principal" e "Entradas/Saídas
    // por tag" com tamanhos antigos (curtos ou largos demais, cortavam ou sobravam
    // espaço) — só toca quem nunca customizou esses cards (ainda no default antigo).
    let _ = conn.execute("UPDATE dashboard_layout SET x = 2, y = 1, size = '1x2' WHERE card_key = 'meta_principal' AND size = '1x1'", []);
    let _ = conn.execute("UPDATE dashboard_layout SET x = 4, y = 1, size = '1x2' WHERE card_key = 'compra_principal' AND size = '1x1'", []);
    let _ = conn.execute(
        "UPDATE dashboard_layout SET x = 0, y = 5, size = '1x2' WHERE card_key = 'entradas_por_tag' AND size IN ('1x1','2x2')",
        [],
    );
    let _ = conn.execute(
        "UPDATE dashboard_layout SET x = 2, y = 5, size = '1x2' WHERE card_key = 'saidas_por_tag' AND size IN ('1x1','2x2')",
        [],
    );
    migrate_dashboard_layout_size_scheme(conn);
    migrate_invoices(conn);
    migrate_yield(conn);
}

/// Rendimento do caixa (`yield_settings`, cache `cdi_rates`, `yield_dismissals`). Tabelas novas, sem
/// coluna nova em tabela existente — basta o mesmo CREATE ... IF NOT EXISTS do init_db.
fn migrate_yield(conn: &Connection) {
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS yield_settings (
            user_id     INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
            enabled     INTEGER NOT NULL DEFAULT 0,
            cdi_pct     REAL    NOT NULL DEFAULT 100,
            grace_days  INTEGER NOT NULL DEFAULT 30,
            retroactive INTEGER NOT NULL DEFAULT 1,
            tag_id      INTEGER NULL REFERENCES tags(id) ON DELETE SET NULL,
            updated_at  TEXT    NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS cdi_rates (
            date TEXT PRIMARY KEY,
            rate REAL NOT NULL
        );
        CREATE TABLE IF NOT EXISTS yield_dismissals (
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            year    INTEGER NOT NULL,
            month   INTEGER NOT NULL,
            PRIMARY KEY (user_id, year, month)
        );",
    );
}

/// Faturas de cartão (cards, invoices, invoice_drafts + colunas de item de fatura
/// em `transactions`). Idempotente: CREATE ... IF NOT EXISTS, ALTERs cujo erro
/// "coluna já existe" é ignorado, e o seed do cartão padrão só insere pra quem não tem.
fn migrate_invoices(conn: &Connection) {
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS cards (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            name       TEXT    NOT NULL,
            created_at TEXT    NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS idx_cards_user ON cards(user_id);
        CREATE TABLE IF NOT EXISTS invoices (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            card_id    INTEGER NOT NULL REFERENCES cards(id),
            name       TEXT    NOT NULL,
            date       TEXT    NOT NULL,
            total      REAL    NOT NULL,
            created_at TEXT    NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT    NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS idx_invoices_card_date ON invoices(card_id, date);
        CREATE TABLE IF NOT EXISTS invoice_drafts (
            card_id    INTEGER PRIMARY KEY REFERENCES cards(id) ON DELETE CASCADE,
            payload    TEXT    NOT NULL,
            updated_at TEXT    NOT NULL DEFAULT (datetime('now'))
        );",
    );
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN invoice_id INTEGER REFERENCES invoices(id) ON DELETE CASCADE", []);
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN invoice_installment_index INTEGER", []);
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN invoice_installment_count INTEGER", []);
    let _ = conn.execute("ALTER TABLE transactions ADD COLUMN is_fixed INTEGER NOT NULL DEFAULT 0", []);
    // Só aqui (não em init_db): pra quem já tinha `transactions`, a coluna só existe depois do ALTER acima.
    let _ = conn.execute("CREATE INDEX IF NOT EXISTS idx_transactions_invoice ON transactions(invoice_id)", []);
    let _ = conn.execute(
        "INSERT INTO cards (user_id, name)
         SELECT u.id, ?1 FROM users u WHERE NOT EXISTS (SELECT 1 FROM cards c WHERE c.user_id = u.id)",
        params![DEFAULT_CARD_NAME],
    );
}

/// Esquema antigo de `dashboard_layout.size`: largura em "unidades" de 2 colunas
/// (1→2, 2→4, 3→6 de GRID_COLS=6). Esquema novo: largura direta em colunas (1..6),
/// pra permitir tamanhos mais estreitos que 1/3 do dashboard (catalog.ts). Como
/// "1x1"/"2x1"/"3x1" são valores válidos nos dois esquemas (com significado
/// diferente), a tradução só pode rodar uma vez — marca concluída em `config`
/// pra nunca dobrar a largura de novo em cima de um valor já migrado.
fn migrate_dashboard_layout_size_scheme(conn: &Connection) {
    let already_migrated = conn
        .query_row("SELECT 1 FROM config WHERE key = 'dashboard_size_scheme_v2'", [], |_| Ok(()))
        .is_ok();
    if already_migrated {
        return;
    }
    let _ = conn.execute(
        "UPDATE dashboard_layout SET size =
            CASE substr(size, 1, 1)
                WHEN '1' THEN '2' || substr(size, 2)
                WHEN '2' THEN '4' || substr(size, 2)
                WHEN '3' THEN '6' || substr(size, 2)
                ELSE size
            END",
        [],
    );
    let _ = conn.execute(
        "INSERT OR REPLACE INTO config (key, value) VALUES ('dashboard_size_scheme_v2', '1')",
        [],
    );
}

/// `dashboard_layout.size` nasceu com `CHECK(size IN ('1x1','2x1','2x2'))`; o
/// catálogo de tamanhos já mudou desde então (ver comentário na CREATE TABLE de
/// `init_db`). SQLite não permite alterar um CHECK existente — reconstrói a
/// tabela sem ele, preservando os dados, só para quem ainda tem o CHECK antigo.
fn migrate_dashboard_layout_drop_size_check(conn: &Connection) {
    let has_check: bool = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'dashboard_layout'",
            [],
            |row| row.get::<_, String>(0),
        )
        .map(|sql| sql.contains("CHECK"))
        .unwrap_or(false);
    if !has_check {
        return;
    }
    let _ = conn.execute_batch(
        "CREATE TABLE dashboard_layout_new (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            card_key   TEXT    NOT NULL,
            x          INTEGER NOT NULL,
            y          INTEGER NOT NULL,
            size       TEXT    NOT NULL,
            visible    INTEGER NOT NULL DEFAULT 1,
            UNIQUE(user_id, card_key)
        );
        INSERT INTO dashboard_layout_new (id, user_id, card_key, x, y, size, visible)
            SELECT id, user_id, card_key, x, y, size, visible FROM dashboard_layout;
        DROP TABLE dashboard_layout;
        ALTER TABLE dashboard_layout_new RENAME TO dashboard_layout;",
    );
}

pub fn month_end_date(year: i64, month: i64) -> String {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    let next_start = chrono::NaiveDate::from_ymd_opt(ny as i32, nm as u32, 1).expect("data válida");
    next_start.pred_opt().expect("data válida").format("%Y-%m-%d").to_string()
}

pub fn prev_year_month(year: i64, month: i64) -> (i64, i64) {
    if month == 1 { (year - 1, 12) } else { (year, month - 1) }
}

pub fn saldo_up_to(conn: &Connection, user_id: i64, end_date: &str) -> Result<f64, String> {
    let base_balance: f64 = conn
        .query_row("SELECT base_balance FROM users WHERE id = ?1", params![user_id], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let net: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(CASE WHEN type = 'in' THEN amount ELSE -amount END), 0)
             FROM transactions WHERE user_id = ?1 AND date <= ?2",
            params![user_id, end_date],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(base_balance + net)
}

pub fn current_saldo(conn: &Connection, user_id: i64) -> Result<f64, String> {
    saldo_up_to(conn, user_id, "9999-12-31")
}

pub fn month_totals(conn: &Connection, user_id: i64, year: i64, month: i64) -> Result<(f64, f64), String> {
    let start = format!("{year:04}-{month:02}-01");
    let end = month_end_date(year, month);
    conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN type='in' THEN amount ELSE 0 END),0),
                COALESCE(SUM(CASE WHEN type='out' THEN amount ELSE 0 END),0)
         FROM transactions WHERE user_id = ?1 AND date >= ?2 AND date <= ?3",
        params![user_id, start, end],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(|e| e.to_string())
}

/// Média mensal de despesas e de lucro (recebido − despesas, mesma definição
/// de `month_totals`) nos últimos `window` meses *fechados* antes de
/// `(cur_year, cur_month)` — o mês corrente e os futuros ficam de fora
/// (parcelas futuras já existem como lançamentos reais e distorceriam a média).
/// Só entram na média os meses com pelo menos uma transação.
/// Retorna `(meses_considerados, despesa_media, lucro_medio)`; com 0 meses, as médias são 0.
pub fn monthly_average(
    conn: &Connection,
    user_id: i64,
    cur_year: i64,
    cur_month: i64,
    window: i64,
) -> Result<(i64, f64, f64), String> {
    let (end_y, end_m) = prev_year_month(cur_year, cur_month);
    let (mut start_y, mut start_m) = (cur_year, cur_month);
    for _ in 0..window {
        (start_y, start_m) = prev_year_month(start_y, start_m);
    }
    let start = format!("{start_y:04}-{start_m:02}-01");
    let end = month_end_date(end_y, end_m);
    conn.query_row(
        "SELECT COUNT(*), COALESCE(AVG(out_total), 0), COALESCE(AVG(in_total - out_total), 0)
         FROM (
             SELECT strftime('%Y-%m', date) AS ym,
                    SUM(CASE WHEN type='in' THEN amount ELSE 0 END) AS in_total,
                    SUM(CASE WHEN type='out' THEN amount ELSE 0 END) AS out_total
             FROM transactions WHERE user_id = ?1 AND date >= ?2 AND date <= ?3
             GROUP BY ym
         )",
        params![user_id, start, end],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )
    .map_err(|e| e.to_string())
}

/// Soma o valor das transações de um tipo no período por tag; transações sem
/// tag nenhuma caem no bucket "Sem tag". Uma transação com N tags conta o
/// valor cheio em cada uma delas (mesma semântica OR usada no filtro por tag).
pub fn tag_breakdown(conn: &Connection, user_id: i64, kind: &str, start: &str, end: &str) -> Result<Vec<(String, f64)>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(tg.name, 'Sem tag') AS label, SUM(tx.amount) AS total
             FROM transactions tx
             LEFT JOIN transaction_tags tt ON tt.transaction_id = tx.id
             LEFT JOIN tags tg ON tg.id = tt.tag_id
             WHERE tx.user_id = ?1 AND tx.type = ?2 AND tx.date >= ?3 AND tx.date <= ?4
             GROUP BY tg.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id, kind, start, end], |row| Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?)))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn years_with_data(conn: &Connection, user_id: i64) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare("SELECT DISTINCT CAST(strftime('%Y', date) AS INTEGER) FROM transactions WHERE user_id = ?1 ORDER BY 1")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id], |row| row.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn months_with_data(conn: &Connection, user_id: i64, year: i64) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT CAST(strftime('%m', date) AS INTEGER) FROM transactions
             WHERE user_id = ?1 AND strftime('%Y', date) = ?2 ORDER BY 1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![user_id, format!("{year:04}")], |row| row.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
        let sql = format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1");
        conn.query_row(&sql, params![column], |_| Ok(())).is_ok()
    }

    #[test]
    fn fresh_install_has_invoice_schema() {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        for col in ["invoice_id", "invoice_installment_index", "invoice_installment_count", "is_fixed"] {
            assert!(has_column(&conn, "transactions", col), "{col}");
        }
        migrate_db(&conn); // idempotente
        conn.execute("INSERT INTO users (name) VALUES ('A')", []).unwrap();
        let card = ensure_default_card(&conn, 1).unwrap();
        assert_eq!(ensure_default_card(&conn, 1).unwrap(), card);
    }

    #[test]
    fn migrates_old_database() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, password_hash TEXT NULL,
                password_salt BLOB NULL, base_balance REAL NOT NULL DEFAULT 0, created_at TEXT NOT NULL DEFAULT (datetime('now')));
             CREATE TABLE transactions (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, type TEXT NOT NULL,
                name TEXT NOT NULL, date TEXT NOT NULL, amount REAL NOT NULL, installment_group_id INTEGER NULL,
                installment_index INTEGER NULL, installment_count INTEGER NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now')), updated_at TEXT NOT NULL DEFAULT (datetime('now')));
             INSERT INTO users (name) VALUES ('Antigo');
             INSERT INTO transactions (user_id, type, name, date, amount) VALUES (1, 'out', 'X', '2026-01-01', 10);",
        )
        .unwrap();
        init_db(&conn).unwrap();
        migrate_db(&conn);
        migrate_db(&conn);
        assert!(has_column(&conn, "transactions", "invoice_id"));
        assert!(has_column(&conn, "transactions", "is_fixed"));
        let cards: i64 = conn.query_row("SELECT COUNT(*) FROM cards WHERE user_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(cards, 1);
        let fixed: bool = conn.query_row("SELECT is_fixed FROM transactions WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert!(!fixed);
    }

    #[test]
    fn deleting_profile_cascades_invoices() {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute("INSERT INTO users (name) VALUES ('A')", []).unwrap();
        let card = ensure_default_card(&conn, 1).unwrap();
        conn.execute("INSERT INTO invoices (user_id, card_id, name, date, total) VALUES (1, ?1, 'F', '2026-01-10', 10)", params![card]).unwrap();
        conn.execute("INSERT INTO transactions (user_id, type, name, date, amount, invoice_id) VALUES (1, 'out', 'I', '2026-01-10', 10, 1)", []).unwrap();
        conn.execute("INSERT INTO invoice_drafts (card_id, payload) VALUES (?1, '{}')", params![card]).unwrap();
        conn.execute("DELETE FROM users WHERE id = 1", []).unwrap();
        for table in ["cards", "invoices", "invoice_drafts", "transactions"] {
            let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap();
            assert_eq!(n, 0, "{table}");
        }
    }

    #[test]
    fn yield_settings_schema_and_fk_actions() {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        migrate_db(&conn); // idempotente
        assert!(has_column(&conn, "yield_settings", "grace_days"));
        assert!(has_column(&conn, "cdi_rates", "rate"));
        conn.execute("INSERT INTO users (name) VALUES ('A')", []).unwrap();
        conn.execute("INSERT INTO tags (user_id, name) VALUES (1, 'Rendimento')", []).unwrap();
        conn.execute("INSERT INTO yield_settings (user_id, enabled, tag_id) VALUES (1, 1, 1)", []).unwrap();
        conn.execute("DELETE FROM tags WHERE id = 1", []).unwrap();
        let tag: Option<i64> = conn.query_row("SELECT tag_id FROM yield_settings WHERE user_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(tag, None, "apagar a tag desliga a regra (SET NULL), não apaga a config");
        conn.execute("DELETE FROM users WHERE id = 1", []).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM yield_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn yield_dismissals_schema_upgrade_and_cascade() {
        // banco de antes da tabela: o migrate cria
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute_batch("DROP TABLE yield_dismissals").unwrap();
        migrate_db(&conn);
        migrate_db(&conn); // idempotente
        assert!(has_column(&conn, "yield_dismissals", "month"));
        conn.execute("INSERT INTO users (name) VALUES ('A')", []).unwrap();
        conn.execute("INSERT INTO yield_dismissals (user_id, year, month) VALUES (1, 2026, 11)", []).unwrap();
        conn.execute("DELETE FROM users WHERE id = 1", []).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM yield_dismissals", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }
}
