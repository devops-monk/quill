//! Dashboards: answers pinned from Ask, refreshed by re-running their SQL.
//!
//! Only SQL that passes the same read-only gate as `ai_ask` can be pinned, so a
//! dashboard can refresh itself without ever writing to the database.

use serde::{Deserialize, Serialize};

use super::ask::rejection_reason;
use crate::connection::AppState;

pub const MAX_TITLE_CHARS: usize = 100;
const MAX_QUESTION_CHARS: usize = 500;
const MAX_SQL_CHARS: usize = 8_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DashboardTile {
    pub id: String,
    pub connection_id: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub schema: String,
    pub title: String,
    #[serde(default)]
    pub question: String,
    pub sql: String,
    /// Display order within the connection's dashboard; assigned on pin.
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub created_at: String,
}

/// Normalize a title: trimmed, falling back to the question, then to "Untitled".
pub fn clean_title(title: &str, question: &str) -> String {
    let pick = if title.trim().is_empty() { question } else { title };
    let pick = pick.trim();
    if pick.is_empty() {
        return "Untitled".to_string();
    }
    pick.chars().take(MAX_TITLE_CHARS).collect()
}

/// Shape checks that need no connection.
pub fn validate_tile(tile: &DashboardTile) -> Result<(), String> {
    if tile.connection_id.trim().is_empty() {
        return Err("A dashboard tile needs a connection.".to_string());
    }
    if tile.sql.trim().is_empty() {
        return Err("The SQL cannot be empty.".to_string());
    }
    if tile.sql.chars().count() > MAX_SQL_CHARS {
        return Err(format!("The SQL is too long (max {MAX_SQL_CHARS} characters)."));
    }
    if tile.question.chars().count() > MAX_QUESTION_CHARS {
        return Err(format!("The question is too long (max {MAX_QUESTION_CHARS} characters)."));
    }
    Ok(())
}

/// Pin a tile: validate it, prove its SQL read-only for the connection's
/// engine, then store it at the end of the dashboard.
pub async fn pin(state: &AppState, mut tile: DashboardTile) -> Result<DashboardTile, String> {
    validate_tile(&tile)?;
    let database_type = state
        .configs
        .read()
        .await
        .get(&tile.connection_id)
        .map(|config| config.db_type)
        .ok_or_else(|| "Unknown connection.".to_string())?;
    tile.sql = tile.sql.trim().trim_end_matches(';').trim().to_string();
    if let Some(reason) = rejection_reason(&tile.sql, database_type) {
        return Err(format!("Only read-only queries can be pinned: {reason}."));
    }
    tile.title = clean_title(&tile.title, &tile.question);
    state.storage.save_dashboard_tile(tile).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(sql: &str) -> DashboardTile {
        DashboardTile {
            id: "t1".into(),
            connection_id: "c1".into(),
            database: String::new(),
            schema: String::new(),
            title: String::new(),
            question: "Top customers".into(),
            sql: sql.into(),
            position: 0,
            created_at: String::new(),
        }
    }

    #[test]
    fn titles_fall_back_to_the_question_and_are_capped() {
        assert_eq!(clean_title("  Revenue  ", "q"), "Revenue");
        assert_eq!(clean_title("", "Top customers"), "Top customers");
        assert_eq!(clean_title(" ", " "), "Untitled");
        assert_eq!(clean_title(&"x".repeat(300), "").chars().count(), MAX_TITLE_CHARS);
    }

    #[test]
    fn tile_validation_catches_missing_and_oversized_fields() {
        assert!(validate_tile(&tile("SELECT 1")).is_ok());
        assert!(validate_tile(&tile("  ")).is_err());
        assert!(validate_tile(&tile(&"x".repeat(8_001))).is_err());
        let mut no_connection = tile("SELECT 1");
        no_connection.connection_id = " ".into();
        assert!(validate_tile(&no_connection).is_err());
    }
}
