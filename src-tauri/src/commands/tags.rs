use crate::db::{DEFAULT_TAG_COLOR, TAG_COLORS};
use crate::models::TagWithUsage;
use crate::AppState;
use rusqlite::{params, Connection, OptionalExtension};
use tauri::State;

/// Mensagens mostradas na janela de tag (iguais às da validação do frontend).
const EMPTY_NAME: &str = "Informe o nome da tag.";
const DUPLICATE_NAME: &str = "Já existe uma tag com esse nome.";
/// Teto do ícone em caracteres (um emoji com seletor/ZWJ ocupa vários code points).
const ICON_MAX_CHARS: usize = 16;

fn map_tag(row: &rusqlite::Row) -> rusqlite::Result<TagWithUsage> {
    Ok(TagWithUsage {
        id: row.get(0)?,
        name: row.get(1)?,
        icon: row.get(2)?,
        color: row.get(3)?,
        usage_count: row.get(4)?,
    })
}

fn unique_violation_message(e: rusqlite::Error) -> String {
    if e.to_string().contains("UNIQUE") {
        DUPLICATE_NAME.to_string()
    } else {
        e.to_string()
    }
}

/// Campos de uma tag já normalizados (nome sem espaços nas pontas, ícone vazio → None).
#[derive(Debug, PartialEq)]
struct TagFields {
    name: String,
    icon: Option<String>,
    color: String,
}

/// Valida nome/ícone/cor de uma tag do perfil `user_id`. `editing` é a tag sendo
/// editada (id, nome atual), excluída da checagem de nome repetido.
///
/// Nome repetido é checado sem diferenciar maiúsculas (em Rust, `to_lowercase`
/// Unicode — o `lower()` do SQLite só dobra ASCII, "ALIMENTAÇÃO" ≠ "alimentação").
/// O índice único `idx_tags_user_name` continua diferenciando (é o do schema
/// antigo); a checagem aqui é que impede o par novo. Ao editar sem mudar o nome,
/// a checagem é pulada: um par antigo "Lazer"/"lazer" ainda pode trocar ícone/cor.
fn validate_tag(
    conn: &Connection,
    user_id: i64,
    editing: Option<(i64, &str)>,
    name: &str,
    icon: Option<String>,
    color: Option<String>,
) -> Result<TagFields, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EMPTY_NAME.to_string());
    }
    let color = color.unwrap_or_else(|| DEFAULT_TAG_COLOR.to_string());
    if !TAG_COLORS.contains(&color.as_str()) {
        return Err(format!("Cor de tag inválida: {color}"));
    }
    let icon = icon.map(|i| i.trim().to_string()).filter(|i| !i.is_empty());
    if icon.as_ref().is_some_and(|i| i.chars().count() > ICON_MAX_CHARS) {
        return Err("Ícone de tag inválido.".to_string());
    }

    let unchanged = editing.is_some_and(|(_, current)| current == name);
    if !unchanged {
        let editing_id = editing.map(|(id, _)| id);
        let mut stmt = conn.prepare("SELECT id, name FROM tags WHERE user_id = ?1").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let lower = name.to_lowercase();
        for row in rows {
            let (id, existing) = row.map_err(|e| e.to_string())?;
            if Some(id) != editing_id && existing.to_lowercase() == lower {
                return Err(DUPLICATE_NAME.to_string());
            }
        }
    }

    Ok(TagFields { name: name.to_string(), icon, color })
}

fn insert_tag(conn: &Connection, user_id: i64, name: &str, icon: Option<String>, color: Option<String>) -> Result<i64, String> {
    let f = validate_tag(conn, user_id, None, name, icon, color)?;
    conn.execute(
        "INSERT INTO tags (user_id, name, icon, color) VALUES (?1, ?2, ?3, ?4)",
        params![user_id, f.name, f.icon, f.color],
    )
    .map_err(unique_violation_message)?;
    Ok(conn.last_insert_rowid())
}

fn save_tag(conn: &Connection, id: i64, name: &str, icon: Option<String>, color: Option<String>) -> Result<(), String> {
    let (user_id, current): (i64, String) = conn
        .query_row("SELECT user_id, name FROM tags WHERE id = ?1", params![id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Tag não encontrada.".to_string())?;
    let f = validate_tag(conn, user_id, Some((id, &current)), name, icon, color)?;
    conn.execute(
        "UPDATE tags SET name = ?1, icon = ?2, color = ?3 WHERE id = ?4",
        params![f.name, f.icon, f.color, id],
    )
    .map_err(unique_violation_message)?;
    Ok(())
}

#[tauri::command]
pub fn list_tags(user_id: i64, state: State<AppState>) -> Result<Vec<TagWithUsage>, String> {
    let conn = state.db.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.name, t.icon, t.color, COUNT(tt.transaction_id)
             FROM tags t
             LEFT JOIN transaction_tags tt ON tt.tag_id = t.id
             WHERE t.user_id = ?1
             GROUP BY t.id
             ORDER BY t.name",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![user_id], map_tag).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Cria uma tag. `icon`/`color` opcionais: a criação rápida (busca de tag na
/// movimentação/fatura) manda só o nome e a tag nasce sem ícone e com a cor padrão.
#[tauri::command]
pub fn create_tag(
    user_id: i64,
    name: String,
    icon: Option<String>,
    color: Option<String>,
    state: State<AppState>,
) -> Result<i64, String> {
    let conn = state.db.lock().unwrap();
    insert_tag(&conn, user_id, &name, icon, color)
}

/// Edita nome, ícone e cor de uma tag (janela de tag da página Tags).
#[tauri::command]
pub fn update_tag(id: i64, name: String, icon: Option<String>, color: Option<String>, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    save_tag(&conn, id, &name, icon, color)
}

#[tauri::command]
pub fn delete_tag(id: i64, state: State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().unwrap();
    conn.execute("DELETE FROM tags WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_connection;
    use std::path::PathBuf;

    fn setup() -> Connection {
        let conn = open_connection(PathBuf::from(":memory:")).unwrap();
        conn.execute("INSERT INTO users (name) VALUES ('A'), ('B')", []).unwrap();
        conn
    }

    fn tag(conn: &Connection, id: i64) -> (String, Option<String>, String) {
        conn.query_row("SELECT name, icon, color FROM tags WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
    }

    #[test]
    fn create_defaults_color_and_normalizes_icon() {
        let conn = setup();
        let id = insert_tag(&conn, 1, "  Mercado ", Some("  ".to_string()), None).unwrap();
        assert_eq!(tag(&conn, id), ("Mercado".to_string(), None, "violet".to_string()));
        let id = insert_tag(&conn, 1, "Pet", Some("🐾".to_string()), Some("teal".to_string())).unwrap();
        assert_eq!(tag(&conn, id), ("Pet".to_string(), Some("🐾".to_string()), "teal".to_string()));
    }

    #[test]
    fn rejects_unknown_color_and_empty_name() {
        let conn = setup();
        assert!(insert_tag(&conn, 1, "X", None, Some("#ff0000".to_string())).is_err());
        assert!(insert_tag(&conn, 1, "X", None, Some("purple".to_string())).is_err());
        assert_eq!(insert_tag(&conn, 1, "   ", None, None), Err(EMPTY_NAME.to_string()));
        let id = insert_tag(&conn, 1, "X", None, None).unwrap();
        assert!(save_tag(&conn, id, "X", None, Some("blue".to_string())).is_err());
        assert_eq!(tag(&conn, id).2, "violet");
    }

    #[test]
    fn duplicate_name_is_case_insensitive_per_profile() {
        let conn = setup();
        let a = insert_tag(&conn, 1, "Alimentação", None, None).unwrap();
        assert_eq!(insert_tag(&conn, 1, "ALIMENTAÇÃO", None, None), Err(DUPLICATE_NAME.to_string()));
        assert_eq!(insert_tag(&conn, 1, "alimentação ", None, None), Err(DUPLICATE_NAME.to_string()));
        // outro perfil pode ter o mesmo nome
        assert!(insert_tag(&conn, 2, "Alimentação", None, None).is_ok());
        let b = insert_tag(&conn, 1, "Lazer", None, None).unwrap();
        assert_eq!(save_tag(&conn, b, "alimentação", None, None), Err(DUPLICATE_NAME.to_string()));
        // trocar só a caixa do próprio nome não conflita consigo mesma
        save_tag(&conn, a, "alimentação", Some("🍴".to_string()), Some("orange".to_string())).unwrap();
        assert_eq!(tag(&conn, a), ("alimentação".to_string(), Some("🍴".to_string()), "orange".to_string()));
    }

    #[test]
    fn legacy_case_duplicates_can_still_change_appearance() {
        let conn = setup();
        // par criado antes da checagem sem caixa (o índice único diferencia)
        conn.execute("INSERT INTO tags (user_id, name) VALUES (1, 'Lazer'), (1, 'lazer')", []).unwrap();
        save_tag(&conn, 2, "lazer", Some("🎮".to_string()), Some("pink".to_string())).unwrap();
        assert_eq!(tag(&conn, 2).2, "pink");
        assert_eq!(save_tag(&conn, 2, "LAZER", None, None), Err(DUPLICATE_NAME.to_string()));
    }

    #[test]
    fn save_tag_renames_keeping_given_appearance() {
        let conn = setup();
        let id = insert_tag(&conn, 1, "Pet", Some("🐾".to_string()), Some("teal".to_string())).unwrap();
        let (icon, color) = (tag(&conn, id).1, Some(tag(&conn, id).2));
        save_tag(&conn, id, "Bichos", icon, color).unwrap();
        assert_eq!(tag(&conn, id), ("Bichos".to_string(), Some("🐾".to_string()), "teal".to_string()));
        assert!(save_tag(&conn, 999, "Y", None, None).is_err());
    }
}
