mod cdi_fetch;
mod commands;
mod db;
mod models;
mod yield_model;

use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

pub struct AppState {
    pub db: Mutex<Connection>,
    pub active_user_id: Mutex<Option<i64>>,
    pub db_path: PathBuf,
}

fn resolve_active_user_id(conn: &Connection) -> Option<i64> {
    let stored: Option<String> = conn
        .query_row("SELECT value FROM config WHERE key = 'last_active_user_id'", [], |row| row.get(0))
        .ok();
    let id: i64 = stored?.parse().ok()?;
    conn.query_row("SELECT 1 FROM users WHERE id = ?1", params![id], |_| Ok(())).ok()?;
    Some(id)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().expect("sem diretório de dados do app");
            std::fs::create_dir_all(&data_dir).expect("falha ao criar diretório de dados");
            let db_path = data_dir.join("gerenciador.db");
            let conn = db::open_connection(db_path.clone()).expect("falha ao abrir o banco");
            let active_user_id = resolve_active_user_id(&conn);

            app.manage(AppState {
                db: Mutex::new(conn),
                active_user_id: Mutex::new(active_user_id),
                db_path,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::users::list_users,
            commands::users::create_user,
            commands::users::get_active_profile,
            commands::users::switch_active_profile,
            commands::users::rename_user,
            commands::users::update_user_base_balance,
            commands::users::delete_user,
            commands::transactions::list_transactions,
            commands::transactions::create_transaction,
            commands::transactions::create_installment_purchase,
            commands::transactions::update_transaction,
            commands::transactions::set_transaction_tags,
            commands::transactions::delete_transaction,
            commands::transactions::delete_installment_group,
            commands::transactions::update_installment_group_name,
            commands::transactions::list_installment_group,
            commands::transactions::get_years_with_data,
            commands::transactions::get_months_with_data,
            commands::targets::list_targets,
            commands::targets::create_target,
            commands::targets::update_target,
            commands::targets::delete_target,
            commands::targets::set_primary_target,
            commands::targets::set_target_completed,
            commands::targets::get_targets_overview,
            commands::tags::list_tags,
            commands::tags::create_tag,
            commands::tags::update_tag,
            commands::tags::delete_tag,
            commands::bills::list_bills,
            commands::bills::create_bill,
            commands::bills::update_bill,
            commands::bills::delete_bill,
            commands::bills::pay_bill,
            commands::invoices::get_default_card,
            commands::invoices::create_invoice,
            commands::invoices::update_invoice,
            commands::invoices::delete_invoice,
            commands::invoices::get_invoice,
            commands::invoices::suggest_invoice_items,
            commands::invoices::get_invoice_draft,
            commands::invoices::save_invoice_draft,
            commands::invoices::delete_invoice_draft,
            commands::export::export_transactions_csv,
            commands::import::import_transactions_csv,
            commands::reports::get_dashboard,
            commands::reports::get_monthly_average,
            commands::yields::get_yield_settings,
            commands::yields::save_yield_settings,
            commands::yields::get_yield_status,
            commands::yields::confirm_yield,
            commands::yields::dismiss_yield_month,
            commands::dashboard_layout::get_dashboard_layout,
            commands::dashboard_layout::save_dashboard_layout,
            commands::logging::write_log,
            commands::logging::open_log_dir,
            commands::backup::get_backup_folder,
            commands::backup::set_backup_folder,
            commands::backup::clear_backup_folder,
            commands::backup::run_backup,
            commands::backup::import_backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
