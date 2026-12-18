//! Load table documents for schema linking from a live connection.
//!
//! Column and foreign-key metadata costs one or two metadata queries per
//! table, so loading is bounded:
//! - Schemas up to `FULL_DETAIL_TABLES` tables load every table's details once.
//! - Larger schemas rank tables by name and comment first, then load details
//!   only for the best `CANDIDATE_TABLES` candidates and the tables their
//!   foreign keys point at. Details accumulate in the cache, so repeated
//!   questions about the same area of a big schema get cheaper.
//! - All detail loading stops at `DETAIL_LOAD_BUDGET`; tables not reached
//!   still appear by name.
//!
//! The cache lives for `CACHE_TTL` and is dropped by [`invalidate`] when the
//! user refreshes metadata.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant};

use super::linker::{ColumnDoc, ForeignKeyDoc, SchemaIndex, TableDoc};
use crate::connection::AppState;
use crate::types::TableInfo;

const FULL_DETAIL_TABLES: usize = 150;
const CANDIDATE_TABLES: usize = 24;
const DETAIL_LOAD_BUDGET: Duration = Duration::from_secs(20);
const CACHE_TTL: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Default)]
struct TableDetails {
    columns: Vec<ColumnDoc>,
    foreign_keys: Vec<ForeignKeyDoc>,
}

struct CachedSchema {
    loaded_at: Instant,
    tables: Vec<TableInfo>,
    details: HashMap<String, TableDetails>,
}

type CacheKey = (String, String, String);

fn cache() -> &'static StdMutex<HashMap<CacheKey, CachedSchema>> {
    static CACHE: OnceLock<StdMutex<HashMap<CacheKey, CachedSchema>>> = OnceLock::new();
    CACHE.get_or_init(|| StdMutex::new(HashMap::new()))
}

fn lock_cache() -> std::sync::MutexGuard<'static, HashMap<CacheKey, CachedSchema>> {
    // A panic while holding the lock leaves only a partially warmed cache
    // behind, which is safe to keep using.
    cache().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Drop cached schema documents for a connection, e.g. after a metadata refresh.
pub fn invalidate(connection_id: &str) {
    lock_cache().retain(|(cached_connection, _, _), _| cached_connection != connection_id);
}

/// How much of one database/schema is currently held in the schema cache.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SchemaIndexStatus {
    pub database: String,
    pub schema: String,
    pub total_tables: usize,
    /// Tables whose columns are loaded. Fewer than `total_tables` means large-schema
    /// mode: the rest are known by name and loaded when a question needs them.
    pub detailed_tables: usize,
    pub age_secs: u64,
    pub expires_in_secs: u64,
}

fn collect_status(cache: &HashMap<CacheKey, CachedSchema>, connection_id: &str) -> Vec<SchemaIndexStatus> {
    let mut out: Vec<SchemaIndexStatus> = cache
        .iter()
        .filter(|((cached_connection, _, _), entry)| {
            cached_connection == connection_id && entry.loaded_at.elapsed() < CACHE_TTL
        })
        .map(|((_, database, schema), entry)| {
            let age = entry.loaded_at.elapsed();
            SchemaIndexStatus {
                database: database.clone(),
                schema: schema.clone(),
                total_tables: entry.tables.len(),
                detailed_tables: entry.details.values().filter(|detail| !detail.columns.is_empty()).count(),
                age_secs: age.as_secs(),
                expires_in_secs: CACHE_TTL.saturating_sub(age).as_secs(),
            }
        })
        .collect();
    out.sort_by(|a, b| (&a.database, &a.schema).cmp(&(&b.database, &b.schema)));
    out
}

/// Cached schemas for a connection, oldest information first by name. Expired
/// entries are not reported.
pub fn status(connection_id: &str) -> Vec<SchemaIndexStatus> {
    collect_status(&lock_cache(), connection_id)
}

/// Drop and rebuild the cache for one database/schema, returning its new status.
pub async fn reindex(
    state: &AppState,
    connection_id: &str,
    database: &str,
    schema: &str,
) -> Result<SchemaIndexStatus, String> {
    lock_cache().remove(&(connection_id.to_string(), database.to_string(), schema.to_string()));
    load_for_question(state, connection_id, database, schema, "").await?;
    status(connection_id)
        .into_iter()
        .find(|entry| entry.database == database && entry.schema == schema)
        .ok_or_else(|| "The schema was loaded but is not cached.".to_string())
}

/// Table documents for one question, plus how complete they are.
pub struct LoadedSchema {
    pub docs: Vec<TableDoc>,
    pub total_tables: usize,
    /// True when some tables appear by name only.
    pub partial: bool,
}

pub async fn load_for_question(
    state: &AppState,
    connection_id: &str,
    database: &str,
    schema: &str,
    question: &str,
) -> Result<LoadedSchema, String> {
    let key: CacheKey = (connection_id.to_string(), database.to_string(), schema.to_string());

    let cached = {
        let mut cache = lock_cache();
        cache.retain(|_, entry| entry.loaded_at.elapsed() < CACHE_TTL);
        cache.get(&key).map(|entry| (entry.tables.clone(), entry.details.clone()))
    };
    let (tables, mut details) = match cached {
        Some(found) => found,
        None => {
            let tables =
                crate::schema::list_tables_core(state, connection_id, database, schema, None, None, None, None, None)
                    .await
                    .map_err(|e| format!("Failed to list tables: {e}"))?;
            (tables, HashMap::new())
        }
    };

    let targets: Vec<String> = if tables.len() <= FULL_DETAIL_TABLES {
        tables.iter().map(|table| table.name.clone()).collect()
    } else {
        let name_index = SchemaIndex::new(build_docs(&tables, &details));
        name_index.search(question, CANDIDATE_TABLES).into_iter().map(|hit| tables[hit.index].name.clone()).collect()
    };

    let deadline = Instant::now() + DETAIL_LOAD_BUDGET;
    let mut queue: Vec<String> = targets;
    let mut position = 0;
    let follow_foreign_keys = tables.len() > FULL_DETAIL_TABLES;
    while position < queue.len() && Instant::now() < deadline {
        let name = queue[position].clone();
        position += 1;
        if !details.contains_key(&name) {
            let loaded = load_details(state, connection_id, database, schema, &name).await;
            details.insert(name.clone(), loaded);
        }
        // In large-schema mode, load the tables a candidate joins to as well,
        // so FK expansion has columns to show.
        if follow_foreign_keys && position <= CANDIDATE_TABLES {
            for fk in &details[&name].foreign_keys {
                if !queue.contains(&fk.ref_table) && tables.iter().any(|t| t.name == fk.ref_table) {
                    queue.push(fk.ref_table.clone());
                }
            }
        }
    }

    {
        let mut cache = lock_cache();
        let entry = cache.entry(key).or_insert_with(|| CachedSchema {
            loaded_at: Instant::now(),
            tables: tables.clone(),
            details: HashMap::new(),
        });
        entry.details.extend(details.iter().map(|(name, detail)| (name.clone(), detail.clone())));
    }

    let docs = build_docs(&tables, &details);
    let partial = docs.iter().any(|doc| !doc.columns_loaded);
    Ok(LoadedSchema { total_tables: tables.len(), docs, partial })
}

fn build_docs(tables: &[TableInfo], details: &HashMap<String, TableDetails>) -> Vec<TableDoc> {
    tables
        .iter()
        .map(|table| {
            let detail = details.get(&table.name);
            TableDoc {
                name: table.name.clone(),
                kind: table.table_type.clone(),
                comment: table.comment.clone().filter(|comment| !comment.trim().is_empty()),
                columns: detail.map(|d| d.columns.clone()).unwrap_or_default(),
                foreign_keys: detail.map(|d| d.foreign_keys.clone()).unwrap_or_default(),
                columns_loaded: detail.is_some_and(|d| !d.columns.is_empty()),
            }
        })
        .collect()
}

/// Columns and foreign keys for one table. Failures degrade to "name only"
/// rather than failing the whole lookup: one unreadable view must not hide
/// the rest of the schema.
async fn load_details(
    state: &AppState,
    connection_id: &str,
    database: &str,
    schema: &str,
    table: &str,
) -> TableDetails {
    let columns = match crate::schema::get_columns_core(state, connection_id, database, schema, table).await {
        Ok(columns) => columns
            .into_iter()
            .map(|column| ColumnDoc {
                name: column.name,
                data_type: column.data_type,
                primary_key: column.is_primary_key,
                nullable: column.is_nullable,
                comment: column.comment.filter(|comment| !comment.trim().is_empty()),
            })
            .collect(),
        Err(error) => {
            log::debug!("[text2sql] columns unavailable for {table}: {error}");
            Vec::new()
        }
    };
    let foreign_keys = match crate::schema::list_foreign_keys_core(state, connection_id, database, schema, table).await
    {
        Ok(keys) => keys
            .into_iter()
            .map(|key| ForeignKeyDoc { column: key.column, ref_table: key.ref_table, ref_column: key.ref_column })
            .collect(),
        Err(error) => {
            log::debug!("[text2sql] foreign keys unavailable for {table}: {error}");
            Vec::new()
        }
    };
    TableDetails { columns, foreign_keys }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str) -> TableInfo {
        TableInfo {
            name: name.into(),
            table_type: "TABLE".into(),
            valid: None,
            comment: Some("  ".into()),
            parent_schema: None,
            parent_name: None,
        }
    }

    #[test]
    fn status_counts_detailed_tables_and_skips_expired_and_other_connections() {
        let detail = |with_columns: bool| TableDetails {
            columns: if with_columns { vec![ColumnDoc { name: "id".into(), ..Default::default() }] } else { vec![] },
            foreign_keys: vec![],
        };
        let entry = |age_secs: u64, tables: &[&str], detailed: &[&str]| CachedSchema {
            loaded_at: Instant::now().checked_sub(Duration::from_secs(age_secs)).unwrap(),
            tables: tables.iter().map(|name| info(name)).collect(),
            details: tables.iter().map(|name| (name.to_string(), detail(detailed.contains(name)))).collect(),
        };
        let mut cache: HashMap<CacheKey, CachedSchema> = HashMap::new();
        cache.insert(("c1".into(), "db".into(), "public".into()), entry(60, &["a", "b", "c"], &["a", "b"]));
        cache.insert(("c1".into(), "db".into(), "audit".into()), entry(0, &["x"], &["x"]));
        cache.insert(("c1".into(), "old".into(), "".into()), entry(CACHE_TTL.as_secs() + 5, &["z"], &["z"]));
        cache.insert(("c2".into(), "db".into(), "public".into()), entry(0, &["q"], &["q"]));

        let found = collect_status(&cache, "c1");
        assert_eq!(found.len(), 2, "expired and other-connection entries are left out");
        assert_eq!(found[0].schema, "audit", "sorted by database then schema");
        let public = &found[1];
        assert_eq!((public.total_tables, public.detailed_tables), (3, 2));
        assert!(public.age_secs >= 60 && public.age_secs < 65);
        assert!(public.expires_in_secs <= CACHE_TTL.as_secs() - 60);
    }

    #[test]
    fn build_docs_marks_tables_without_details_as_name_only() {
        let mut details = HashMap::new();
        details.insert(
            "orders".to_string(),
            TableDetails {
                columns: vec![ColumnDoc { name: "id".into(), data_type: "int".into(), ..Default::default() }],
                foreign_keys: vec![],
            },
        );
        let docs = build_docs(&[info("orders"), info("customers")], &details);
        assert!(docs[0].columns_loaded);
        assert!(!docs[1].columns_loaded);
        assert_eq!(docs[0].comment, None, "blank comments are dropped");
    }

    #[test]
    fn invalidate_drops_only_the_named_connection() {
        let entry = || CachedSchema { loaded_at: Instant::now(), tables: vec![], details: HashMap::new() };
        {
            let mut cache = lock_cache();
            cache.insert(("text2sql-a".into(), "db".into(), "".into()), entry());
            cache.insert(("text2sql-b".into(), "db".into(), "".into()), entry());
        }
        invalidate("text2sql-a");
        let cache = lock_cache();
        assert!(!cache.contains_key(&("text2sql-a".into(), "db".into(), "".into())));
        assert!(cache.contains_key(&("text2sql-b".into(), "db".into(), "".into())));
    }
}
