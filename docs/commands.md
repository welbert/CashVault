# Tauri Commands

All registered in `src-tauri/src/lib.rs` (`invoke_handler![...]`), implemented in `src-tauri/src/commands/<domain>.rs`.
Typed wrapper on the frontend: `src/lib/api.ts` (`api.<domain>.<method>`) — no component calls `invoke()` directly.

Arguments are passed in camelCase on the JS side and automatically converted to snake_case for the Rust parameters (Tauri v2 default behavior) — the names below are already in Rust format.

## Profiles (`commands/users.rs`)

| Command | Signature | Notes |
|---|---|---|
| `list_users` | `() -> Vec<UserSummary>` | |
| `create_user` | `(name, base_balance: Option<f64>) -> i64` | seeds the 8 default tags and becomes the active profile |
| `get_active_profile` | `() -> Option<UserSummary>` | reads `AppState.active_user_id` |
| `switch_active_profile` | `(user_id) -> ()` | writes `config.last_active_user_id` |
| `rename_user` | `(user_id, name) -> ()` | |
| `update_user_base_balance` | `(user_id, base_balance) -> ()` | |
| `delete_user` | `(user_id) -> ()` | cascades to transactions/goals/tags/bills/cards/invoices/invoice drafts |

`create_user` also seeds the default tags, Dashboard layout and the default card (`db::ensure_default_card`).

## Transactions (`commands/transactions.rs`)

| Command | Signature | Notes |
|---|---|---|
| `list_transactions` | `(user_id, year?, month?, start_date?, end_date?, tag_ids?: Vec<i64>) -> Vec<Transaction>` | tag filter is OR; without `year`/`month`/`start_date`/`end_date` returns everything. `Transaction` also carries `invoice_id`, `invoice_name`, `invoice_installment_index/count`, `is_fixed` (invoice items) |
| `create_transaction` | `(user_id, kind, name, date, amount, tag_ids?) -> i64` | one-time entry |
| `create_installment_purchase` | `(user_id, name, first_date, total_amount, installment_count, tag_ids?) -> Vec<i64>` | generates N rows in a single SQL transaction |
| `update_transaction` | `(id, name, date, amount, tag_ids?: Vec<i64>) -> ()` | edits only the specific row; `tag_ids: Some([])` clears the tags, `None` keeps them. Rejects invoice items (`invoice_id` set) |
| `delete_transaction` | `(id) -> ()` | a single row. Rejects invoice items (`invoice_id` set) |
| `delete_installment_group` | `(group_id) -> usize` | all installments in the group |
| `update_installment_group_name` | `(group_id, name) -> ()` | renames all installments at once |
| `list_installment_group` | `(group_id) -> Vec<Transaction>` | for the "view installments" screen |
| `get_years_with_data` / `get_months_with_data` | `(user_id[, year]) -> Vec<i64>` | feeds the year/month selectors |

## Credit-card invoices (`commands/invoices.rs`)

Schema and rules in `docs/database.md` (`cards` + `invoices` + `invoice_drafts`). `InvoiceItemInput = { name, amount, tag_ids, installment_index?, installment_count?, is_fixed }`.

| Command | Signature | Notes |
|---|---|---|
| `get_default_card` | `(user_id) -> Card` | the profile's default card (lowest id), created if missing. The frontend uses it while there's no card UI |
| `create_invoice` | `(card_id, name, date, total, items: Vec<InvoiceItemInput>) -> i64` | validates (`validate_invoice`: items sum == total in integer cents, no empty/zero item, label 1 ≤ k ≤ n ≤ 999 — a k/n that doesn't fit i64 or is fractional deserializes as 0 and fails here with the "parcela inválida" message instead of a raw serde error), inserts header + one `out` transaction per item (date = payment date) and deletes the card's draft — single SQL transaction. Tag ids that aren't tags of the card's profile are ignored |
| `update_invoice` | `(id, name, date, total, items) -> ()` | same validation; updates the header and **replaces all items** atomically. Card doesn't change |
| `delete_invoice` | `(id) -> ()` | deletes the invoice and all its transactions |
| `get_invoice` | `(id) -> Invoice` | header + `items: Vec<InvoiceItem>` (with tags), in insertion order |
| `suggest_invoice_items` | `(card_id) -> Option<InvoiceSuggestion>` | items carried over from the card's last invoice (`next_invoice_items`); `None` if the card has no invoice yet |
| `get_invoice_draft` | `(card_id) -> Option<InvoiceDraft>` | `{ card_id, payload, updated_at }` (`updated_at` is SQLite UTC) |
| `save_invoice_draft` | `(card_id, payload) -> ()` | upsert; `payload` must be valid JSON |
| `delete_invoice_draft` | `(card_id) -> ()` | |

## Goals & future purchases (`commands/targets.rs`)

| Command | Signature |
|---|---|
| `list_targets` | `(user_id, kind?: "goal"\|"purchase") -> Vec<Target>` (already with `pct`/`remaining`/`is_primary`) |
| `create_target` | `(user_id, kind, name, target_value) -> i64` |
| `update_target` | `(id, name, target_value) -> ()` |
| `delete_target` | `(id) -> ()` |
| `set_primary_target` | `(id) -> ()` — clears `is_primary` for every other target of the same `(user_id, kind)`, then sets it on `id` (one transaction); this is what the Dashboard's "Meta/Compra principal" cards show |

## Tags (`commands/tags.rs`)

| Command | Signature |
|---|---|
| `list_tags` | `(user_id) -> Vec<TagWithUsage>` (includes `usage_count`) |
| `create_tag` | `(user_id, name) -> i64` (friendly error if name is duplicated) |
| `rename_tag` | `(id, name) -> ()` |
| `delete_tag` | `(id) -> ()` (doesn't warn about usage — that's the frontend's job, using `usage_count`) |

## Bills (`commands/bills.rs`)

| Command | Signature | Notes |
|---|---|---|
| `list_bills` | `(user_id, year, month) -> Vec<BillStatus>` | `paid`/`paid_amount`/`paid_transaction_id` computed for the given period |
| `create_bill` | `(user_id, name, frequency, due_month?: i64, estimated_value) -> i64` | |
| `update_bill` | `(id, name, frequency, due_month?, estimated_value) -> ()` | |
| `delete_bill` | `(id) -> ()` | already-paid transactions keep existing (`bill_id` becomes NULL) |
| `pay_bill` | `(user_id, bill_id, year, month?: i64, amount, date) -> i64` | creates the payment transaction; returns its id |

## Reports (`commands/reports.rs`)

`get_dashboard(user_id, year, month) -> DashboardData` — a single round-trip with everything the Dashboard needs:
`month_totals`, `month_history` (previous months of the year — `MonthSummary { year, month, in_total, out_total, lucro }`), `saldo_atual`, `saldo_history` (with `pct_change` vs the previous month's saldo), `year_series` (12 months, for the chart), `year_balance_up_to_month`, `years_with_data`, `months_with_data`, `in_by_tag`/`out_by_tag` (`Vec<TagAmount { label, total }>` for the selected month — one bucket per tag plus `"Sem tag"` for untagged transactions; a transaction with multiple tags counts in full toward each one, same OR semantics as the tag filter elsewhere; capped at the top 5 by value with the rest collapsed into `"Outros"`, see `TAG_CHART_LIMIT` in `commands/reports.rs`), `monthly_average` (`MonthlyAverage { months_count, avg_out, avg_lucro, current_saldo }` — `current_saldo` is the profile's total current balance (`db::current_saldo`, same base as goals/purchases), independent of the selected month; average monthly expenses and lucro over the last 12 *closed* months before the **actual current** month, regardless of the selected year/month; the current and future months are excluded because future installments already exist as real entries; only months with at least one transaction count, `months_count = 0` means no data — see `db::monthly_average`, `AVERAGE_WINDOW_MONTHS`).

All aggregation is done in SQL (Rust), rather than bringing raw rows to TS to sum — see `db.rs` (`month_totals`, `saldo_up_to`, `prev_year_month`, etc).

## Cash yield (`commands/yields.rs`)

Schema in `docs/database.md` (`yield_settings`, `cdi_rates`, `yield_dismissals`). Model in `src-tauri/src/yield_model.rs` (pure, unit-tested), HTTP in `src-tauri/src/cdi_fetch.rs`.

| Command | Signature | Notes |
|---|---|---|
| `get_yield_settings` | `(user_id) -> YieldSettings { enabled, cdi_pct, grace_days, retroactive, tag_id? }` | defaults (disabled, 100, 30, true, None) when the profile has no row |
| `save_yield_settings` | `(user_id, enabled, cdi_pct, grace_days, retroactive, tag_id?) -> ()` | upsert; `0 < cdi_pct ≤ 1000`, `0 ≤ grace_days ≤ 3650`, tag must belong to the profile |
| `get_yield_status` | `async (user_id) -> YieldStatus` | see below |
| `confirm_yield` | `(user_id, year, month, amount) -> i64` | launches a month's yield ("Confirmar"/"Ajustar"): creates the `in` entry `"Rendimento <mmm>/<yyyy>"` (e.g. `Rendimento nov/2026`), date = last day of that month, tagged with the rule's tag, amount rounded to cents; returns its id. Under the DB lock and inside one SQL transaction it **rejects a month that is already launched** (same `find_launch` rule as the status — any tagged `in` entry in the month, including one created in Movimentações), so a stale status or a double click never creates a second entry. Also rejects: amount < R$ 0,01, rule inactive (disabled or no tag), invalid/future month, and the current month before its last day |
| `dismiss_yield_month` | `(user_id, year, month) -> ()` | "Dispensar" on the previous-month banner: `INSERT OR IGNORE` into `yield_dismissals`; creates no transaction. `get_yield_status` stops returning that month as `previous` |

`YieldStatus { active, tag_id, rates_available, fetch_failed, current?, previous? }`, `YieldMonthStatus { year, month, last_day, recognized, pending, estimated, as_of, can_confirm, launched?: YieldLaunch { transaction_id, name, date, amount } }`. Always about the **actual current** month (not the Dashboard's selected one): `current` is evaluated up to today (inclusive); `previous` is the previous month evaluated up to its last day, returned only when it isn't launched, isn't dismissed (`yield_dismissals`) and its yield is > 0 — or, when no CDI rate is cached at all (`rates_available = false`, e.g. first use offline), with `recognized = 0` if the profile had a positive balance at its end, so the value can be entered by hand. `can_confirm` is true for `previous`, and for `current` only on the last calendar day of the month. `active = false` (disabled or no tag) → nothing else is computed.

**Flow / threading:** async command. (1) With the DB lock: reads settings, launch/dismissal status and which CDI dates are missing from the cache for `[start of the oldest evaluated month − grace_days, today]` — releases the lock. (2) If any already-published business day is missing (day D is published on D+1), fetches that range on a blocking thread (`tauri::async_runtime::spawn_blocking` + `ureq`, 15 s timeout) — never on the UI thread, never holding the mutex — then re-locks and `INSERT OR REPLACE`s. The same `(from, to)` isn't retried for 15 minutes (`FETCH_RETRY_SECS`). HTTP 404 "Value(s) not found" = no data (not an error). Network failure → logged (`warn`), `fetch_failed = true`, uses the cache; never an error to the Dashboard. (3) Re-reads settings/launch/dismissal status (something may have changed during the fetch), loads cached rates + the profile's transactions with date ≤ today and runs `yield_model::simulate` (`build_status`, unit-tested with a fixed date).

**Model (`yield_model::simulate`):** lots built from `base_balance` (an already-matured lot) + transactions in date order (inflows before outflows on the same day); outflows consume the oldest lots first (FIFO); outflows beyond every lot become a deficit that later inflows repay first. Each business day d accrues `remaining × rate_d/100 × cdi_pct/100` on every lot alive at end of day d (the deposit day counts; money that leaves on d doesn't earn d). A lot matures at the start of `deposit + grace_days`: if `retroactive`, its accumulated pending is recognized on that day, otherwise discarded; after that it's recognized daily. Consuming part of an immature lot discards that part's pending proportionally. Unconfirmed yield never compounds. Days without a published rate after the last known one (today, network failure) use the last known rate on weekdays that aren't national holidays (`is_business_day`: fixed holidays + Carnaval Mon/Tue, Good Friday, Corpus Christi from Easter, Consciência Negra since 2024) and flag the month `estimated`.

## Dashboard layout (`commands/dashboard_layout.rs`)

| Command | Signature | Notes |
|---|---|---|
| `get_dashboard_layout` | `(user_id) -> Vec<DashboardLayoutItem { card_key, x, y, size, visible }>` | if the profile has zero rows (predates the feature), seeds the default layout first (`db::seed_default_dashboard_layout`), then returns it — a dashboard never renders empty |
| `save_dashboard_layout` | `(user_id, items: Vec<DashboardLayoutItem>) -> ()` | replaces the whole set of rows for that profile in one transaction (delete all + re-insert); called with a short debounce on every drag/resize/add/remove/show/hide in the Dashboard's edit mode — there's no separate "save" step |

## Export (`commands/export.rs`)

`export_transactions_csv(path, user_id, year?, month?, start_date?, end_date?) -> usize` — same date filter as `list_transactions` (but no tag filter). Invoice items are exported as normal `saida` rows; the `parcela` column falls back to the invoice item's "k/n" label when the row isn't part of an installment group. Uses the `csv` crate (correctly escapes commas/quotes). Path is chosen on the frontend via `@tauri-apps/plugin-dialog`.

## Import (`commands/import.rs`)

`import_transactions_csv(path, user_id) -> ImportResult { imported: usize, errors: Vec<String> }` — reads the same `tipo,nome,data,valor[,parcela]` header as the export (column order doesn't matter, `parcela` is ignored — every row becomes a plain one-time transaction, never an installment group). Tolerant of CSVs edited in Excel pt-BR: auto-detects `;` as the delimiter, accepts `1.234,56` or `1234.56` for `valor` and `dd/mm/aaaa` or `aaaa-mm-dd` for `data`, strips a UTF-8 BOM if present. Runs inside a single SQL transaction; invalid rows are skipped and reported in `errors` (1-indexed CSV line number) instead of aborting the whole import.

## Backup (`commands/backup.rs`)

| Command | Signature | Notes |
|---|---|---|
| `get_backup_folder` | `() -> Option<String>` | reads `config.backup_folder` |
| `set_backup_folder` | `(path) -> ()` | upserts `config.backup_folder`; chosen on the frontend via `@tauri-apps/plugin-dialog`'s directory picker |
| `clear_backup_folder` | `() -> ()` | deletes the `config.backup_folder` row — disables automatic backup |
| `run_backup` | `() -> ()` | no-op if no folder is configured; otherwise copies the live `.db` file to `<folder>/cashvault-backup.db`, overwriting the previous backup. Called once on every app startup (`AppShell` mount) and immediately after picking/changing the folder in Settings |
| `import_backup` | `(path) -> ()` | validates the chosen `.db` file (must have a `users` table) before touching anything, then swaps `AppState`'s live connection for an in-memory one and overwrites the real db file with it — the frontend must call `relaunch()` (`@tauri-apps/plugin-process`) right after, since the in-memory swap leaves the running process with a dead connection until restart |

## Logs (`commands/logging.rs`)

| Command | Notes |
|---|---|
| `write_log(level, message)` | called by `src/logger.ts`, never directly by components |
| `open_log_dir()` | opens the logs folder in the file explorer (used in Settings → Diagnostics) |
