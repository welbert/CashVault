# Database

SQLite via `rusqlite` (`bundled` feature — does not depend on SQLite being installed on the system).
Single file: `gerenciador.db` in the app's data directory (see `docs/architecture.md`).

`PRAGMA foreign_keys = ON;` is set on every connection opened (`db::open_connection`) — without it the `ON DELETE CASCADE`/`SET NULL` below would do nothing.

## Schema/migration pattern (`src-tauri/src/db.rs`)

Two functions, called in this order in `open_connection`:

1. **`init_db`** — `CREATE TABLE IF NOT EXISTS` with the **complete, current** schema of each table. This is what runs on a brand-new installation from scratch.
2. **`migrate_db`** — idempotent `ALTER TABLE ... ADD COLUMN` (the "column already exists" error is ignored via `let _ = ...`) for databases that already existed **before** a new column/table was added.

**Rule when adding a new column/table:** it needs to go in both places — the `CREATE TABLE` inside `init_db` (for fresh installs) **and** as an `ALTER TABLE` in `migrate_db` (for those who already had the database). Any `CREATE INDEX` that depends on that new column can only run **after** it's guaranteed to exist — i.e., inside `migrate_db`, never inside the same `execute_batch` block of `init_db` right after the `CREATE TABLE IF NOT EXISTS` of the table that received it (this already caused a real bug: see the commit/history of `idx_transactions_bill` — the index was placed in `init_db` and broke on any database predating the Bills feature, because there the table already existed without the column and the `CREATE TABLE IF NOT EXISTS` became a no-op).

**Partial unique index** (used by `idx_targets_primary`, one row flagged `is_primary` per `(user_id, kind)`): `CREATE UNIQUE INDEX ... ON table(cols) WHERE flag_column = 1`. Same placement rule as above — lives in `migrate_db` only, since it depends on a column that may not exist yet on an existing database at `init_db` time.

**Dropping a `CHECK` constraint** (used once, for `dashboard_layout.size` — see below): SQLite has no `ALTER TABLE ... DROP CONSTRAINT`. `migrate_db` detects a stale `CHECK` by reading `sqlite_master.sql` for the table (`sql.contains("CHECK")`) and, only if found, rebuilds the table without it (`CREATE TABLE ..._new` with the fixed schema → `INSERT INTO ..._new SELECT ...` → `DROP TABLE` old → `RENAME TO`). Gated on the detection so it only runs once per database, ever. Prefer this over baking a `CHECK` around a vocabulary that's still expected to change (see `migrate_dashboard_layout_drop_size_check` in `db.rs`).

## Tables

### `users` — profiles
| Column          | Type | Notes |
|-----------------|------|-------|
| `id`            | INTEGER PK | |
| `name`          | TEXT NOT NULL | |
| `password_hash` | TEXT NULL | reserved — no password implemented yet |
| `password_salt` | BLOB NULL | reserved |
| `base_balance`  | REAL NOT NULL DEFAULT 0 | starting balance before the first entry |
| `created_at`    | TEXT | |

Deleting a user does `ON DELETE CASCADE` on `transactions`, `targets`, `tags`, `bills`, `cards` (→ `invoice_drafts`), `invoices`, `yield_settings`, `yield_dismissals`.

### `transactions` — entries (income/expenses)
| Column | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `user_id` | INTEGER → `users(id)` CASCADE | |
| `type` | TEXT CHECK IN ('in','out') | |
| `name` | TEXT NOT NULL | |
| `date` | TEXT (`YYYY-MM-DD`) | |
| `amount` | REAL | installment value when part of a group; full value otherwise |
| `installment_group_id` | INTEGER NULL → self-reference `transactions(id)` | id of the group's 1st installment (points to itself) |
| `installment_index` / `installment_count` | INTEGER NULL | 1-based / group total |
| `bill_id` | INTEGER NULL → `bills(id)` **SET NULL** | which bill this payment came from |
| `bill_year` / `bill_month` | INTEGER NULL | period this payment settles (month is only used for monthly bills) |
| `invoice_id` | INTEGER NULL → `invoices(id)` **CASCADE** | set when the row is an item of a credit-card invoice (see `invoices`) |
| `invoice_installment_index` / `invoice_installment_count` | INTEGER NULL | "k/n" **label** of an invoice item (e.g. "2/10"), both NULL or both set with 1 ≤ k ≤ n (validated in `commands/invoices.rs`, no SQL CHECK). Pure display/auto-fill info — **unrelated** to `installment_group_*`, which generates N future rows; never mix the two |
| `is_fixed` | INTEGER NOT NULL DEFAULT 0 | "Fixo" marker of an invoice item (fixed vs variable spending); 0 for everything else |
| `created_at` / `updated_at` | TEXT | |

CHECK: the three installment fields are either all NULL or all filled in together.

Installment purchases generate **N real rows**, one per month (not a single record with informational metadata) — `create_installment_purchase` inserts everything in a single SQL transaction, with the last installment absorbing the rounding remainder so the sum matches exactly.

`bill_id` uses `ON DELETE SET NULL` on purpose: **deleting a bill never deletes the transactions already recorded**, they just lose the reference to the originating bill.

Indexes: `(user_id, date)`, `(installment_group_id)`, `(bill_id, bill_year, bill_month)`, `(invoice_id)` (the last one only in `migrate_db`, per the rule above).

Invoice items can't be edited/deleted on their own: `update_transaction`/`delete_transaction` reject rows with `invoice_id` (the invoice sum would break) — only `update_invoice`/`delete_invoice` touch them.

### `targets` — goals and future purchases
| Column | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `user_id` | → `users(id)` CASCADE | |
| `kind` | TEXT CHECK IN ('goal','purchase') | |
| `name` | TEXT | |
| `target_value` | REAL | |
| `is_primary` | INTEGER NOT NULL DEFAULT 0 | which one the Dashboard's "Meta/Compra principal" card shows |
| `priority` | INTEGER NOT NULL DEFAULT 0 | **unused** — left from the v0.5.0 priority queue, which was removed. Not read or written by the app anymore (new rows keep the DEFAULT 0); kept only because dropping a column in SQLite would need a table rebuild |
| `icon` | TEXT NULL | emoji; NULL → the frontend shows 🎯 (goal) / 🛒 (purchase) |
| `completed_at` | TEXT NULL | purchases only: set by "✓ Compra concluída" (`datetime('now')`, UTC), NULL = active |

Goals (`goal`) and future purchases (`purchase`) live in the **same table** with a discriminator. Progress is "the whole balance vs each target": every active item is compared **alone** with the profile's total balance (`db::current_saldo`, no reset per year/month) — the saldo is not split between items. `list_targets` returns `covered`/`pct`/`missing`/`surplus` already computed, and `get_targets_overview` returns the sum of all active items against the same saldo ("Todos os objetivos juntos") — exact semantics in `docs/commands.md`. Display order is creation order (`id`). (v0.5.0 had a single priority queue that split the saldo; it was removed because the client found it confusing.)

**Completed purchases** (`completed_at` set) are excluded from the overview totals and can't be primary. Completing does not create any transaction (the user records the actual expense in Movimentações, if they want). Reopening only clears `completed_at`.

**Migration** (`migrate_target_priority`): idempotent `ALTER TABLE` for `icon`/`completed_at`/`priority`. The initial numbering of the queue (`priority = 1..N` per profile in `id` order, i.e. creation order, goals and purchases mixed) runs **only when the `priority` ALTER succeeds** — i.e. once, on the start that creates the column; on every later start the ALTER fails ("duplicate column") and the user's order is never rewritten. The numbering is harmless leftover now that `priority` is unused.

At most one `is_primary = 1` row per `(user_id, kind)`, enforced by the partial unique index `idx_targets_primary`. `set_primary_target` clears the flag for every other target of the same profile+kind before setting it on the chosen one (single transaction); it rejects a completed purchase, and completing the primary purchase clears its flag. Set from the ★ button in `TargetList` (Metas & Compras); when none is flagged, the Dashboard (and the ★ shown in the list) fall back to the **first-created active item of that kind** (lowest `id`, `effectivePrimary` in `src/lib/targets.ts`) — completed purchases are never chosen.

### `tags` + `transaction_tags` — tags (many-to-many)
```
tags(id, user_id → users CASCADE, name, icon NULL, color NOT NULL DEFAULT 'violet', created_at)
                                                             -- unique (user_id, name)
transaction_tags(transaction_id → transactions CASCADE,
                  tag_id → tags CASCADE,
                  PRIMARY KEY (transaction_id, tag_id))
```
Every tag disappears along with the profile or the transaction (cascade on both sides). `list_tags` returns `usage_count` (join with `transaction_tags`) used to warn before deleting a tag in use. Tag filtering in `list_transactions` matches **any** of the selected tags (OR), not all of them.

New profiles are born with 8 default tags (`db::DEFAULT_TAGS`, seeded in `create_user`): Lazer, Viagem, Alimentação, Transporte, Saúde, Moradia, Assinaturas, Educação — each with its own icon and color.

`icon` is an optional emoji (NULL → the frontend shows 🏷️). `color` is a **palette key**, never a hex: one of `db::TAG_COLORS` (`violet, rose, amber, emerald, sky, pink, teal, orange`), validated in `commands/tags.rs`; `src/lib/tagColors.ts` maps the key to Tailwind classes and to the chart hex. Both columns were added by `migrate_tag_appearance` (idempotent `ALTER TABLE`) — tags that existed before get `icon = NULL` and `color = 'violet'`. Then `migrate_tag_colors_spread` runs **once** (flag `config.tag_colors_spread_v1`, same pattern as `dashboard_size_scheme_v2`): per profile, every tag still untouched (`icon IS NULL` and the default color) gets the palette keys round-robin in name order (case-insensitive), so migrated tags aren't all purple. Customized tags (with an icon or another color) are never touched; the seeded default tags have icons, so they never qualify; and since it runs once, a tag later created by the quick-create (no icon, default color) stays as created.

Name uniqueness: the unique index `idx_tags_user_name` is case-sensitive (unchanged since the first schema). `create_tag`/`update_tag` additionally reject a name equal to another tag of the same profile **ignoring case** (compared with Rust's Unicode `to_lowercase`, since SQLite's `lower()` only folds ASCII). The check is skipped when an edit keeps the exact current name, so a legacy pair like "Lazer"/"lazer" can still change icon/color.

### `bills` — recurring bills
| Column | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `user_id` | → `users(id)` CASCADE | |
| `name` | TEXT | |
| `frequency` | TEXT CHECK IN ('monthly','yearly') | |
| `due_month` | INTEGER NULL | only filled in (1-12) when `frequency = 'yearly'` |
| `estimated_value` | REAL | expected value, editable at any time |

**There is no boolean "paid" field** — payment status is always derived: is there a row in `transactions` with that `bill_id` and the `bill_year`/`bill_month` of the period being asked about? "Mark as paid" (`pay_bill`) just creates a normal linked expense transaction; "undo payment" is simply deleting that transaction (`delete_transaction`) — there's no dedicated undo logic.

"Pending" rule used on the Dashboard (computed in the frontend, not the backend): a monthly bill counts as pending if there's no payment in the current month; a yearly bill only becomes pending starting from `due_month` (and stays pending in the following months until paid).

### `dashboard_layout` — customizable Dashboard layout
| Column | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `user_id` | → `users(id)` CASCADE | |
| `card_key` | TEXT | matches a key in `CARD_CATALOG` (`src/components/dashboard-cards/catalog.ts`), e.g. `"lucro_mes"` |
| `x` / `y` | INTEGER | grid coordinates, in grid units (see below) — **not** a linear position |
| `size` | TEXT | one of the 18 values in `CardSize` (`"1x1"` .. `"6x3"`), no `CHECK` (see migration note above) |
| `visible` | INTEGER NOT NULL DEFAULT 1 | `0` when the user removed the card via the "Adicionar card" drawer — row (and its `x`/`y`/`size`) is kept, not deleted, so it reappears where it was if re-added |

Unique on `(user_id, card_key)` — one row per card per profile. `x`/`y`/`w`/`h` feed `react-grid-layout` directly; `w`/`h` aren't stored, they're derived from `size` via `SIZE_DIMENSIONS` in the frontend catalog (grid is 6 columns fixed — `GRID_COLS` — width step = 1 column, height step = 1 row of 180px). Each catalog entry declares its own `allowedSizes` (a card is never offered a size that doesn't fit its content); resizing snaps to the nearest allowed size, never freeform.

The width numbering used to be in 2-column steps (`"1x1"` .. `"3x3"`, i.e. `1/2/3` → `2/4/6` columns) before it became direct columns (`1..6`). Pre-existing rows are translated by a one-time, self-guarded data migration (`db.rs`'s `migrate_dashboard_layout_size_scheme`, guarded by the `dashboard_size_scheme_v2` key in `config` — see below) — it can't be a blind re-run on every start like the other migrations here, since e.g. `"2x1"` is a valid value in *both* schemes with a different meaning.

Seeded on profile creation (`db::seed_default_dashboard_layout`, next to `seed_default_tags` in `create_user`) from `DEFAULT_DASHBOARD_LAYOUT`. Profiles that predate this feature get the same seed lazily, the first time `get_dashboard_layout` is called and finds zero rows for that user — so no dashboard ever renders empty. A card added to the catalog later does **not** retroactively appear for existing profiles — it only shows up in the "Adicionar card" drawer until the user adds it manually (new profiles created afterward do get it, via the updated `DEFAULT_DASHBOARD_LAYOUT`).

Layout changes (drag, resize, add/remove/show/hide) autosave with a short debounce (`save_dashboard_layout` replaces the whole per-profile row set in one transaction) — there is no explicit "save"/"discard" step in the edit mode ("✎ Personalizar" / "✓ Concluir" just toggles whether the grid accepts drag/resize).

### `cards` + `invoices` + `invoice_drafts` — credit-card invoices ("Fatura")
```
cards(id, user_id → users CASCADE, name, created_at)
invoices(id, user_id → users CASCADE, card_id → cards, name, date, total REAL, created_at, updated_at)
invoice_drafts(card_id PK → cards CASCADE, payload TEXT, updated_at)
```
An invoice is a header (name, **payment date**, total) plus N items, and **each item is a real `out` row in `transactions`** with `invoice_id` set and `date` = the invoice payment date — so tag charts, month totals, balance and CSV export work unchanged. `create_invoice`/`update_invoice` validate in integer cents that the items sum exactly to `total` (no empty/zero item, valid "k/n" label) and write header + items in a single SQL transaction; `update_invoice` replaces all items (delete + re-insert); `delete_invoice` removes the items too (`invoice_id` is `ON DELETE CASCADE`, and the command also deletes them explicitly).

**Cards:** the schema supports N cards per profile but there is no card UI yet. Every profile has a default card ("Cartão principal") — the profile's lowest-id card (`db::ensure_default_card`): seeded in `create_user` next to the default tags, created in `migrate_db` for every pre-existing user without one (idempotent `INSERT ... WHERE NOT EXISTS`), and lazily by `get_default_card` as a safety net. All invoice commands take a `card_id`, so a card selector can be added later without backend changes. `invoices.card_id` has no ON DELETE action (a future "delete card" must decide what to do with its invoices).

**Drafts:** at most one per card (`card_id` is the PK). `payload` is JSON opaque to the backend (format `InvoiceDraftPayload` in `src/lib/invoice.ts`); `create_invoice` deletes the card's draft in the same transaction.

**Auto-fill:** `suggest_invoice_items(card_id)` takes the card's last invoice (`ORDER BY date DESC, id DESC`) and returns the items that carry over (`next_invoice_items`, unit-tested): "k/n" with k < n → (k+1)/n; `is_fixed` → comes back (without label if its k/n had already finished); anything else (no label and not fixed, or finished and not fixed) doesn't.

### `yield_settings` + `cdi_rates` — cash yield ("Rendimento")
```
yield_settings(user_id PK → users CASCADE, enabled INTEGER DEFAULT 0, cdi_pct REAL DEFAULT 100,
               grace_days INTEGER DEFAULT 30, retroactive INTEGER DEFAULT 1,
               tag_id → tags SET NULL, updated_at)
cdi_rates(date TEXT PK 'YYYY-MM-DD', rate REAL)          -- global, not per profile
```
`yield_settings` is a **generic yield rule** per profile (no institution is named anywhere — the values are user configuration): % of CDI, grace period in calendar days counted **per deposit** (0 = none), whether the grace-period yield is credited retroactively when a deposit matures, and the tag that marks a confirmed yield entry. No row = defaults (disabled). The feature is inactive when `enabled = 0` or `tag_id IS NULL` — deleting the tag sets it to NULL (`ON DELETE SET NULL`), which turns the feature off without losing the rest of the config.

`cdi_rates` caches the Banco Central SGS series 12 (CDI, % per business day) — only business days appear. Filled lazily by `get_yield_status` (only the dates it needs and doesn't have yet; see `docs/commands.md`).

**"Lançado" is derived, like bills' "paid"**: a month counts as launched if an `in` transaction tagged with `yield_settings.tag_id` exists in it. Confirming creates that transaction through `confirm_yield` (date = last day of the month; rejects a month that is already launched, atomically under the lock); editing uses `update_transaction`; undoing is deleting it. The confirmed yield then becomes a normal deposit in the next simulations.

### `yield_dismissals` — dismissed previous-month yield

```
yield_dismissals(user_id → users CASCADE, year INTEGER, month INTEGER,
                 PRIMARY KEY (user_id, year, month))
```

One row per month the user chose not to launch ("Dispensar" on the previous-month banner of "Saldo em caixa", `dismiss_yield_month`). It only hides the banner: `get_yield_status` doesn't return a dismissed month as `previous`. It doesn't affect the "launched" derivation — a tagged entry created later in Movimentações still counts as launched.

All three tables are new (no new column on an existing table), so `migrate_db` only repeats the `CREATE TABLE IF NOT EXISTS` (`migrate_yield`).

### `config` — generic key/value
```
config(key TEXT PRIMARY KEY, value TEXT NOT NULL)
```
Today it holds `last_active_user_id` (profile remembered across restarts), `backup_folder` (chosen folder for automatic `.db` backup, see `commands/backup.rs`), and `dashboard_size_scheme_v2` (one-time-migration marker, see `dashboard_layout` above). Same pattern as `Personal.TOTP`.
