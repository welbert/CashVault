# Frontend

## Routes (`src/App.tsx`)

```
/perfil/novo                outside ProfileGate — create profile screen

<ProfileGate>                checks get_active_profile, redirects or shows selector
  <AppShell>                 sidebar + <Outlet/>
    /                Dashboard.tsx
    /movimentacoes   Movimentacoes.tsx
    /contas          Contas.tsx
    /metas           ComprasEMetas.tsx
    /tags            TagsManager.tsx
    /configuracoes   Configuracoes.tsx
```

`ProfileGate` (`src/components/layout/ProfileGate.tsx`) is the only place that decides between: loading / inline profile selector / redirect to `/perfil/novo` / actually rendering the app.

## Pages (`src/pages/`)

| File | Content |
|---|---|
| `CreateProfile.tsx` | name + starting balance (optional) |
| `Dashboard.tsx` | owns all shared state (modals, month's transactions/bills/tags, primary goal/purchase) and renders `<DashboardGrid>` (see "Dashboard customizável" below) + the pending-bill banner (fixed, outside the grid) |
| `Movimentacoes.tsx` | filterable table (dynamic year via `get_years_with_data`, month, tags), CSV export |
| `Contas.tsx` | bill list with status for the **actual current** month/year (does not follow the Dashboard selector) |
| `ComprasEMetas.tsx` | two sections (`kind='goal'` / `kind='purchase'`) using the same `TargetList` |
| `TagsManager.tsx` | create/rename/delete tag, with a warning of how many transactions use it before deleting |
| `Configuracoes.tsx` | edit current profile, switch/create/delete profile, cash-yield rule ("Rendimento do caixa": enable toggle, % do CDI, carência in calendar days, "retroativo ao fim da carência" toggle, yield tag select — `api.yields.getSettings/saveSettings`), theme, backup, open logs folder |

## Reusable components (`src/components/`)

| File | Use |
|---|---|
| `MoneyInput.tsx` | **every R$ value field uses this component** — never a raw `<input type="number">`. "Digit enters from the right" mask (1 → R$0.01, one more 0 → R$0.10), with backspace removing the last digit. Optional `className` replaces the default classes (compact inline use, e.g. the yield editor inside "Saldo em caixa"). See section below. |
| `TagPicker.tsx` | simple grid of tag chips — used only for the tag filter in `Movimentacoes` |
| `TagAssignPicker.tsx` | variant used in `TransactionModal` to **assign** tags: shows up to 8 most-used tags (sorted by `usageCount`, keeping already-selected ones visible even outside the top 8) and a "+" button that opens a search among the remaining tags or creates a new one on the spot (`onCreate`) |
| `TransactionModal.tsx` | create/edit an income or expense entry; one-time/installment toggle; "apply name to all installments" checkbox when editing an installment; uses `TagAssignPicker`. **New expense only:** "Saída simples" / "Fatura" toggle — "Fatura" renders `InvoiceCreatePanel` (kept mounted but hidden after first opened, so toggling doesn't lose input); its dirty flag joins the modal's `attemptClose` check. Registering a "Saída simples" while the hidden Fatura panel has unsaved content asks first (`ConfirmModal` "Descartar a fatura digitada?") instead of silently losing it — switching modes alone never asks, since the panel stays mounted |
| `InvoiceFields.tsx` | controlled form of a credit-card invoice: name, payment date, total (`MoneyInput`), items (description, `MoneyInput` value, tags via `TagAssignPicker` with `limit={0}` — only selected chips + "+", parcela "k/n", "Fixo" checkbox, "sugerido da fatura anterior" badge), distributed-vs-total bar/message and the "Lançar diferença em Outros" button. Validation lives in `src/lib/invoice.ts` (`checkInvoice`, integer cents) |
| `InvoiceCreatePanel.tsx` | "Fatura" mode of Nova saída: loads the profile's default card (`api.cards.getDefault`), then its draft if any, else the auto-fill suggestion from the card's previous invoice (banner explains where the items came from); "Registrar fatura" (enabled only when `checkInvoice(...).canSubmit`), "Salvar rascunho", "Descartar rascunho" (`ConfirmModal`) |
| `InvoiceModal.tsx` | view of a registered invoice (opened from any of its items): items with tags/parcela/fixo, fixed vs variable subtotals, total; "Editar fatura" (same `InvoiceFields`, replaces all items atomically via `update_invoice`) and "Excluir fatura" (`ConfirmModal`, deletes its transactions). Discarding unsaved edits remembers the intent: from Esc/✕/backdrop it closes the modal, from "Cancelar edição" it only leaves edit mode |
| `InstallmentGroupModal.tsx` | view/delete installments of an installment purchase |
| `TargetModal.tsx` / `TargetList.tsx` | modal and list shared between goals and future purchases; `TargetList` also renders a ★/☆ button per row to set `is_primary` (`onSetPrimary`) — the filled star is whichever is currently primary, falling back to the first-created one if none is flagged yet |
| `BillModal.tsx` / `PayBillModal.tsx` | create/edit a bill; record a payment (amount + date) |
| `TransactionRow.tsx` | entry row — shows an installment badge (clickable → opens `InstallmentGroupModal`) and tag chips. **Invoice items** (`invoiceId` set) show the invoice name (clickable) + their "k/n" label, and have no edit/delete of their own: the ✎ calls `onViewInvoice` (→ `InvoiceModal`), mirroring `onViewGroup`. Pages/cards that list transactions must pass `onViewInvoice` (Movimentações and the Dashboard's `MovimentoDoMesCard` do) |
| `YearMonthBar.tsx` | Dashboard's year/month selector — years come from `yearsWithData` + current year + selected year (never a fixed window) |
| `ConfirmModal.tsx` | generic confirmation modal (title + message + Confirm/Cancel, `danger` variant) — **replaces `window.confirm()`**, which doesn't work in this app's Tauri WebView2 (returns immediately without showing any dialog). Every "are you sure?" in the app goes through this |
| `DeleteTransactionModal.tsx` | delete confirmation for an entry (Dashboard and Movimentações); if the transaction is part of an installment purchase, shows 3 options (cancel / this installment only / all installments) instead of `ConfirmModal`'s default Confirm/Cancel |
| `charts/FlowChart.tsx` / `charts/GoalDonut.tsx` / `charts/TagPieChart.tsx` | `react-chartjs-2` wrappers — `TagPieChart` caps at 5 slices + "Outros" (matching the backend's `TAG_CHART_LIMIT`) and uses its own fixed categorical palette (not the theme's brand accent — see "Theme convention" below) |
| `layout/AppShell.tsx` | sidebar (app icon + name + version via `getVersion()`, nav, current profile) + `<Outlet/>` |
| `dashboard-cards/` | see "Dashboard customizável" below |
| `layout/ProfileGate.tsx` | route gate (see above) |
| `ToastContainer.tsx` | renders the toasts from `ToastContext` |

## Hooks and context

| File | Content |
|---|---|
| `context/ProfileContext.tsx` | active profile + `refresh()` — source of truth, consumed via `hooks/useActiveProfile.ts` |
| `context/ToastContext.tsx` | `useToast().show(message, "success"\|"error")` — always use this instead of leaving a silent error in an `invoke` catch |
| `hooks/useDashboard.ts` | fetches `get_dashboard` for the current (userId, year, month), exposes `reload()` |
| `hooks/useDashboardLayout.ts` | fetches/mutates the Dashboard's `dashboard_layout` rows for a profile — `editMode`, `updateLayout` (drag/resize), `addCard`/`removeCard` (visibility). Every mutation autosaves with a ~500ms debounce (`api.dashboardLayout.save`) — there's no explicit save/discard |
| `hooks/useEscapeClose.ts` | `useEscapeClose(active, onClose)` — closes a modal/dialog on Esc; used by every modal in the app (`TransactionModal`, `TargetModal`, `BillModal`, `PayBillModal`, `InstallmentGroupModal`, `InvoiceModal`, `ConfirmModal`). Active handlers form a stack and **only the topmost (most recently activated) one receives Esc**, so Esc on a `ConfirmModal` opened over a form modal closes just the confirmation. The handler is read through a ref, so a new `onClose` each render doesn't change the stack order |

## Modals: closing with unsaved data

`TransactionModal`, `TargetModal`, `BillModal` and `PayBillModal` keep a snapshot of the initial values (via `useRef`, updated in the reset `useEffect`) and compute a `dirty` flag by comparing against the current state. Closing the modal (Esc, clicking outside, or the `✕` button) goes through an `attemptClose` function: if `dirty`, it opens a "leave without saving?" `ConfirmModal` instead of closing directly.

**Careful when nesting a `ConfirmModal` inside another already-open modal:** the `ConfirmModal`'s backdrop calls `e.stopPropagation()` before `onCancel()` — without that, the click would bubble up to the parent modal's backdrop (which also closes on outside click) and immediately reopen the confirmation.

## `src/lib/`

- `api.ts` — the only place that calls `invoke()`. TS types mirror the Rust `camelCase` structs (see `docs/commands.md`). When adding a new command, add it here too.
- `invoice.ts` — pure helpers of the "Fatura" form: `InvoiceFormState`/`InvoiceFormItem`, `toCents`, `parseParcela` ("k/n" → `{index,count}` / `null` / `"invalid"`; 1 ≤ k ≤ n ≤ 999, same cap as the backend), `checkInvoice` (distributed vs total in integer cents + item problems → `canSubmit`; the backend revalidates the same rules), conversions from/to `Invoice`, `InvoiceSuggestion` and the draft JSON (`InvoiceDraftPayload`, stored opaque in `invoice_drafts.payload`).
- `format.ts` — `fmt()` (pt-BR currency), `fmtDate()`, `fmtPct()`, `fmtShort()` (abbreviated currency without cents for narrow spaces: `R$ 850`, `R$ 1,9k`, `R$ 123k`, `R$ 1,2mi`, `−R$ 345`, never `−R$ 0` — pair it with a `title` showing `fmt()`), `fmtMonthYear()` (`"outubro de 2028"`), `centsSign()` (−1/0/1 decided in integer cents — **use it for any positive/negative/zero decision on a money value** coming from SQLite `REAL` sums, so float residue like `5e-17` is neutral; `fmt()` also prints it as `R$ 0,00`, not `R$ -0,00`).

## Theme convention (tokens)

Never use a fixed Tailwind color (`bg-slate-900`, `text-gray-400`, etc.) for background/text/border — always the tokens defined in `src/index.css` and mapped via `@theme inline`:

| Category | Utilities |
|---|---|
| Background | `bg-theme-bg` `bg-theme-surface` `bg-theme-raised` `bg-theme-hover` |
| Border | `border-theme-border` |
| Text | `text-theme-1` `text-theme-2` `text-theme-3` `text-theme-4` |

Accent colors (`violet-*`, `rose-*`, `emerald-*`, `amber-*`) are intentionally fixed in component code — they don't need to become a token. `rose-*`/`emerald-*`/`amber-*` are semantic (expenses, success, alert) and always render the same regardless of theme.

`violet-*` is the exception: it's the app's *brand* accent (primary button, active nav, highlighted values, `FlowChart`/`GoalDonut`), and it does change per theme — but never by touching component code. `src/index.css` redefines the actual CSS variables Tailwind generates for the violet scale (`--color-violet-300/400/500/700`) inside each `[data-theme="..."]` block, so every existing `violet-300`/`violet-400`/`violet-500`/`violet-700` class (including with opacity, e.g. `bg-violet-400/10`) automatically resolves to that theme's hue. New code should keep using plain `violet-*` classes — never invent a new accent token or hardcode a hex for something meant to track the brand color.

### Themes

| Theme (`Theme` type in `src/theme.ts`) | Label | Accent hue |
|---|---|---|
| `dark` | Escuro (padrão) | Cyan — "Slate Graphite" neutral-gray palette |
| `violet-dark` | Violet Dark | Violet — the original palette |
| `midnight-blue` | Midnight Blue | Blue |
| `light` | Claro | Violet |
| `system` | Sistema | resolves to `dark` or `light` per OS preference |

Chart.js renders to `<canvas>`, which can't take a CSS `var(...)` as a color — components that need the live accent color (`FlowChart`, `GoalDonut`) read it via `themeColor("--color-violet-300", fallback)` (`src/theme.ts`), which resolves the CSS variable through `getComputedStyle` once at mount. This is only safe because these charts live on routes that fully remount on navigation (theme switching happens on the separate Configurações screen) — it is **not** reactive to a live theme change on the same mounted page.

**Gotcha:** only `violet-300`/`violet-400`/`violet-500`/`violet-700` are overridden per theme in `src/index.css` (the only shades the app currently uses). A new component that reaches for a different shade (`violet-200`, `violet-600`, `violet-800`, ...) will silently get Tailwind's real (always-violet) color instead of the active theme's hue. Stick to the 4 existing shades for anything meant to track the theme; if a 5th shade is genuinely needed, add its override to all 4 theme blocks in `index.css` at the same time.

## Interactive states (hover)

Every clickable element needs a visible `hover:` state — there is no exception for "it's obviously a button". Two established patterns, used everywhere in the app:

- **Primary gradient button** (`bg-gradient-to-br from-violet-700 to-violet-400`, e.g. "Salvar", "Registrar entrada", `ConfirmModal`'s confirm button): add `transition hover:brightness-110`; if the button can be `disabled`, also add `disabled:hover:brightness-100` so the brighten effect doesn't apply while disabled.
- **Outlined toggle/chip, unselected state** (`border-theme-border bg-theme-bg text-theme-3`, e.g. `TagPicker` chips, the "À vista/Parcelado" and "Mensal/Anual" toggles, the theme picker in Configurações): add `hover:border-violet-400/50` (or `hover:border-violet-400 hover:text-theme-1` when the button needs to read clearly as "about to be selected", like the theme picker). The *selected* state doesn't need its own hover — it's already visually distinct.

`YearMonthBar`'s month/year pills use a third variant (`hover:scale-105`, a light zoom instead of a color change) — acceptable, but prefer one of the two patterns above for anything new.

## Dashboard customizável (`src/components/dashboard-cards/`, `react-grid-layout`)

The Dashboard's 11 cards (Lucro do mês, Resultado mensal, Saldo em caixa, Média mensal, Resumo do mês, Movimento do mês, Meta/Compra principal, Fluxo de caixa, Entradas/Saídas por tag) are independent components in `dashboard-cards/`, registered in a catalog and laid out by `react-grid-layout` (`DashboardGrid.tsx`) instead of being hardcoded JSX in `Dashboard.tsx`.

- **`catalog.ts`** — `CARD_CATALOG: Record<CardKey, { label, allowedSizes, component }>`. `component` gets one shared prop shape (`DashboardCardProps`): all the data + callbacks any card might need (`data`, `year`/`month`, `monthTxns`, `primaryGoal`/`primaryPurchase`, `onEditTransaction`, etc.) — cards are "dumb", they never fetch their own data (same pattern as `TransactionRow`). `Dashboard.tsx` still owns all of that state; adding a card here is the only step needed for it to become draggable/resizable.
- **Sizes** — `CardSize` is one of 18 values (`"1x1"` .. `"6x3"`), generated into `SIZE_DIMENSIONS` (`catalog.ts`) as `{w, h}`: width is a direct column count (1..`GRID_COLS = 6`), height in units of 1 row (180px, `ROW_HEIGHT` in `DashboardGrid.tsx`). Each catalog entry's `allowedSizes` is the subset that actually fits its content (e.g. donut+legend cards are narrow-tall `2x2`/`2x3`, never wide — a wide `4x2` for those wastes both width and height; the flow chart is the opposite, `6xN` only). Resizing always snaps to the nearest *allowed* size (`gridConstraints.ts`'s `allowedSizeConstraint`, a `react-grid-layout` `LayoutConstraint`) — never freeform. The width numbering changed once (was 2-column steps `1/2/3` → `2/4/6`, now direct columns `1..6`) — pre-existing saved layouts are translated by a one-time, self-guarded data migration in `db.rs`'s `migrate_dashboard_layout_size_scheme`.
- **Card layout inside its cell**: a card's root element must fill `h-full` **and** constrain its own scrollable region — either `overflow-y-auto` directly on the root (whole card scrolls, fine for fixed-shape content like `GoalDonut`/`FlowChart` cards) or, when there's a fixed "header" followed by a variable-length list (history, transactions), `flex h-full flex-col overflow-hidden` on the root with `flex-1 min-h-0 overflow-y-auto` on the list section. **Never** a bare `max-h-*` on an inner section without the outer being flex+`min-h-0` — the list will just overflow past the card's fixed pixel height instead of scrolling (this shipped once as a real bug, in `LucroDoMesCard`/`SaldoEmCaixaCard`).
- **Card keys are persisted** (`dashboard_layout.card_key`) — renaming a card only changes its `label`, never its `CardKey`. Example: "Resultado mensal" (lucro per month with a green/red/neutral dot, `fmtShort` value, full value in `title`) is still `variacao_mensal`, from when it showed % change.
- **Média mensal** (`media_mensal`, `MediaMensalCard.tsx`) — gasto médio, lucro médio and "o caixa cobre ~N meses" (`monthlyAverage.currentSaldo / avgOut` — the total current saldo, not the selected month's `saldoAtual`, floored; `—` when `avgOut = 0`, `0` when saldo ≤ 0), from `DashboardData.monthlyAverage` (last 12 closed months, see `docs/commands.md`). Empty state when `monthsCount = 0`. It's in the default layout for new profiles only (`DEFAULT_DASHBOARD_LAYOUT`); existing layouts add it via the drawer.
- **Rendimento** (Saldo em caixa, `YieldSection.tsx`) — `Dashboard.tsx` fetches `api.yields.getStatus` (re-fetched whenever `data` reloads) and passes `yieldStatus`, `yieldBusy` + `onConfirmYield`/`onEditYield`/`onDismissYield` through `DashboardCardProps`. Shown under the total only when the feature is active and the selected month is the actual current month. States: current month not launched → "Rendimento estimado: +R$ X" (+ "R$ Y em carência" with tooltip when `pending > 0`; "≈" when the CDI fetch failed), "Confirmar"/"Ajustar" disabled (tooltip with the unlock date) until the month's last day; previous month not launched → amber row with "Confirmar"/"Ajustar"/"Dispensar" enabled ("Dispensar" asks in a `ConfirmModal` rendered by `Dashboard.tsx` — not inside the card, whose grid transform would break the fixed overlay — then calls `api.yields.dismissMonth`; the banner doesn't come back); launched → "Rendimento: +R$ X ✓ lançado" + "Editar"; no rate cached at all → "taxa CDI indisponível" + "Ajustar" (manual value, same last-day lock for the current month; the previous-month banner then shows only "Ajustar"/"Dispensar"). "Ajustar"/"Editar" swap the row for an inline compact `MoneyInput` + Salvar/Cancelar. Confirm/adjust call `api.yields.confirm` (`confirm_yield`: creates the `in` entry "Rendimento dez/2026", date = last day of that month, configured tag, and rejects an already-launched month); edit uses `update_transaction` (tags kept). While a confirm/edit/dismiss runs, `yieldBusy` (kept in `Dashboard`, since the reload unmounts the grid) disables the buttons, and before the reload `yieldStatus` is cleared and in-flight status requests are ignored (sequence ref) — the block only reappears with the fresh status, never with the stale "not launched" one. The yield block and the history list share the card's single `overflow-y-auto` region, so the card stays usable at `2x1`.
- **Previsão** (Meta/Compra principal, `forecast.ts`'s `forecastLabel`) — actual current month + `ceil(missing / avgLucro)` months, shown as "outubro de 2028"; "meta atingida"/"compra atingida" when nothing is missing, "sem previsão" when `monthsCount = 0` or `avgLucro ≤ 0`, "mais de 100 anos" past 1200 months.
- **`DashboardGrid.tsx`** — wraps `react-grid-layout`'s `GridLayout` (`useContainerWidth()` for the container's live pixel width, no `WidthProvider` — that's the pre-v2 API, see `react-grid-layout/legacy` if ever needed). Edit mode (pencil "✎ Personalizar" / "✓ Concluir") toggles `dragConfig.enabled`/`resizeConfig.enabled`; outside it the grid is read-only. `AddCardDrawer.tsx` lists catalog entries not currently visible, for the "+ Adicionar card" button (only shown in edit mode).
- **CSS**: `react-grid-layout/css/styles.css` is imported once in `src/index.css`, with its placeholder/resize-handle colors overridden right below to use the app's theme tokens instead of the library's hardcoded ones (red placeholder, black-ish handle) — see the comment there.
- **Persistence**: `useDashboardLayout` — see the hooks table above. Backend/schema: `docs/database.md`'s `dashboard_layout` section, `docs/commands.md`'s "Dashboard layout" section.

## No i18n

The app is pt-BR only (a personal tool, unlike `Personal.TOTP`). Strings live directly in the components; the few shared ones (month names) are in `src/strings.ts`. Don't introduce `i18next` unless the scope changes to support another language.
