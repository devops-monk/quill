//! Text2SQL evaluation harness.
//!
//! A dataset is a fixture SQLite database (`setup_sql`) plus questions with a
//! gold SQL each. A case passes on *execution accuracy*: the SQL the pipeline
//! returns must produce the same result set as the gold SQL, so equivalent
//! queries written differently still pass. Table recall (did the answer touch
//! the tables the gold query needs) is reported alongside as a diagnostic.
//!
//! The pipeline under test is [`ask::answer_question`](super::ask), driven by
//! any [`Completer`]: a scripted one in CI, a live model for real scores.

use rusqlite::{types::ValueRef, Connection};
use serde::Deserialize;

use super::ask::{answer_question, tables_used, Completer};
use super::linker::{ColumnDoc, ForeignKeyDoc, TableDoc};
use super::verified::VerifiedQuery;
use crate::ai::AiConfig;
use crate::models::connection::DatabaseType;

#[derive(Debug, Clone, Deserialize)]
pub struct EvalDataset {
    pub name: String,
    /// Statements that build and fill the fixture database.
    pub setup_sql: Vec<String>,
    pub cases: Vec<EvalCase>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EvalCase {
    pub id: String,
    pub question: String,
    pub gold_sql: String,
    /// Row order matters (the question asks for a ranking). Default: it does not.
    #[serde(default)]
    pub ordered: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Pass,
    /// The SQL ran but returned a different result set.
    WrongResult,
    /// The SQL was returned but failed to execute.
    ExecError(String),
    /// The pipeline gave no SQL (model error, or only unsafe/unparseable replies).
    NoAnswer(String),
}

#[derive(Debug, Clone)]
pub struct CaseOutcome {
    pub id: String,
    pub verdict: Verdict,
    pub sql: Option<String>,
    pub attempts: usize,
    /// Share of the gold query's tables that the answer also used (1.0 when the gold uses none).
    pub table_recall: f32,
}

#[derive(Debug, Clone)]
pub struct EvalReport {
    pub dataset: String,
    pub outcomes: Vec<CaseOutcome>,
}

impl EvalReport {
    pub fn passed(&self) -> usize {
        self.outcomes.iter().filter(|o| o.verdict == Verdict::Pass).count()
    }

    /// Execution accuracy in `0.0..=1.0`.
    pub fn accuracy(&self) -> f32 {
        if self.outcomes.is_empty() {
            return 0.0;
        }
        self.passed() as f32 / self.outcomes.len() as f32
    }

    pub fn mean_table_recall(&self) -> f32 {
        if self.outcomes.is_empty() {
            return 0.0;
        }
        self.outcomes.iter().map(|o| o.table_recall).sum::<f32>() / self.outcomes.len() as f32
    }

    /// Cases where the repair loop had to run.
    pub fn repaired(&self) -> usize {
        self.outcomes.iter().filter(|o| o.attempts > 1).count()
    }

    pub fn summary(&self) -> String {
        let mut out = format!(
            "{}: {}/{} correct ({:.0}%), table recall {:.0}%, {} needed repair\n",
            self.dataset,
            self.passed(),
            self.outcomes.len(),
            self.accuracy() * 100.0,
            self.mean_table_recall() * 100.0,
            self.repaired()
        );
        for outcome in self.outcomes.iter().filter(|o| o.verdict != Verdict::Pass) {
            out.push_str(&format!("  FAIL {}: {:?}\n", outcome.id, outcome.verdict));
            if let Some(sql) = &outcome.sql {
                out.push_str(&format!("       {sql}\n"));
            }
        }
        out
    }
}

/// Build the fixture database for a dataset.
pub fn build_fixture(dataset: &EvalDataset) -> Result<Connection, String> {
    let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    for statement in &dataset.setup_sql {
        conn.execute_batch(statement).map_err(|e| format!("fixture setup failed on `{statement}`: {e}"))?;
    }
    Ok(conn)
}

/// Table documents (columns, keys, foreign keys) read from a SQLite database,
/// in the shape the schema linker expects.
pub fn docs_from_sqlite(conn: &Connection) -> Result<Vec<TableDoc>, String> {
    let names: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    let mut docs = Vec::new();
    for name in names {
        let quoted = name.replace('"', "\"\"");
        let columns = {
            let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{quoted}\")")).map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(ColumnDoc {
                        name: row.get(1)?,
                        data_type: row.get(2)?,
                        nullable: row.get::<_, i64>(3)? == 0,
                        primary_key: row.get::<_, i64>(5)? > 0,
                        comment: None,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };
        let foreign_keys = {
            let mut stmt =
                conn.prepare(&format!("PRAGMA foreign_key_list(\"{quoted}\")")).map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(ForeignKeyDoc { ref_table: row.get(2)?, column: row.get(3)?, ref_column: row.get(4)? })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };
        docs.push(TableDoc {
            name,
            kind: "table".to_string(),
            comment: None,
            columns,
            foreign_keys,
            columns_loaded: true,
        });
    }
    Ok(docs)
}

/// Run SQL and return every cell as a canonical string (numbers rounded to 6
/// decimals, so `2` and `2.0` compare equal and float noise does not fail a case).
pub fn run_canonical(conn: &Connection, sql: &str) -> Result<Vec<Vec<String>>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let width = stmt.column_count();
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let mut cells = Vec::with_capacity(width);
        for index in 0..width {
            cells.push(match row.get_ref(index).map_err(|e| e.to_string())? {
                ValueRef::Null => "NULL".to_string(),
                ValueRef::Integer(value) => canonical_number(value as f64),
                ValueRef::Real(value) => canonical_number(value),
                ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                ValueRef::Blob(bytes) => format!("blob:{}", bytes.len()),
            });
        }
        out.push(cells);
    }
    Ok(out)
}

fn canonical_number(value: f64) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    if rounded == rounded.trunc() && rounded.abs() < 1e15 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

/// Whether two result sets are the same. Unordered comparison ignores row
/// order; column order always matters, because the question fixes the output.
pub fn results_match(gold: &[Vec<String>], predicted: &[Vec<String>], ordered: bool) -> bool {
    if gold.len() != predicted.len() {
        return false;
    }
    if ordered {
        return gold == predicted;
    }
    let (mut a, mut b) = (gold.to_vec(), predicted.to_vec());
    a.sort();
    b.sort();
    a == b
}

fn table_recall(gold_sql: &str, predicted_sql: Option<&str>, table_names: &[String]) -> f32 {
    let needed = tables_used(gold_sql, table_names);
    if needed.is_empty() {
        return 1.0;
    }
    let Some(predicted_sql) = predicted_sql else { return 0.0 };
    let used = tables_used(predicted_sql, table_names);
    needed.iter().filter(|table| used.contains(table)).count() as f32 / needed.len() as f32
}

/// Run every case of a dataset through the pipeline and score it.
pub async fn run_dataset<C: Completer>(
    completer: &C,
    config: &AiConfig,
    dataset: &EvalDataset,
    remembered: &[VerifiedQuery],
) -> Result<EvalReport, String> {
    let conn = build_fixture(dataset)?;
    let docs = docs_from_sqlite(&conn)?;
    let table_names: Vec<String> = docs.iter().map(|doc| doc.name.clone()).collect();
    let mut outcomes = Vec::new();

    for case in &dataset.cases {
        let gold = run_canonical(&conn, &case.gold_sql)
            .map_err(|e| format!("gold SQL for case `{}` does not run: {e}", case.id))?;
        let answer =
            answer_question(completer, config, DatabaseType::Sqlite, docs.clone(), remembered, &case.question).await;
        let outcome = match answer {
            Err(reason) => CaseOutcome {
                id: case.id.clone(),
                verdict: Verdict::NoAnswer(reason),
                sql: None,
                attempts: 0,
                table_recall: table_recall(&case.gold_sql, None, &table_names),
            },
            Ok(answer) => {
                let verdict = match run_canonical(&conn, &answer.sql) {
                    Err(error) => Verdict::ExecError(error),
                    Ok(rows) if results_match(&gold, &rows, case.ordered) => Verdict::Pass,
                    Ok(_) => Verdict::WrongResult,
                };
                CaseOutcome {
                    id: case.id.clone(),
                    verdict,
                    attempts: answer.attempts,
                    table_recall: table_recall(&case.gold_sql, Some(&answer.sql), &table_names),
                    sql: Some(answer.sql),
                }
            }
        };
        outcomes.push(outcome);
    }
    Ok(EvalReport { dataset: dataset.name.clone(), outcomes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(data: &[&[&str]]) -> Vec<Vec<String>> {
        data.iter().map(|row| row.iter().map(|c| c.to_string()).collect()).collect()
    }

    #[test]
    fn unordered_comparison_ignores_row_order_but_ordered_does_not() {
        let a = rows(&[&["1", "x"], &["2", "y"]]);
        let b = rows(&[&["2", "y"], &["1", "x"]]);
        assert!(results_match(&a, &b, false));
        assert!(!results_match(&a, &b, true));
        assert!(!results_match(&a, &rows(&[&["1", "x"]]), false));
    }

    #[test]
    fn column_order_always_matters() {
        assert!(!results_match(&rows(&[&["1", "x"]]), &rows(&[&["x", "1"]]), false));
    }

    #[test]
    fn numbers_compare_across_integer_and_real() {
        let conn = Connection::open_in_memory().unwrap();
        let ints = run_canonical(&conn, "SELECT 2, 0.1 + 0.2").unwrap();
        let reals = run_canonical(&conn, "SELECT 2.0, 0.3").unwrap();
        assert!(results_match(&ints, &reals, true));
    }

    #[test]
    fn docs_include_keys_and_foreign_keys() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE a (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE b (id INTEGER PRIMARY KEY, a_id INTEGER REFERENCES a(id));",
        )
        .unwrap();
        let docs = docs_from_sqlite(&conn).unwrap();
        assert_eq!(docs.len(), 2);
        assert!(docs[0].columns[0].primary_key);
        assert!(!docs[0].columns[1].nullable);
        assert_eq!(docs[1].foreign_keys[0].ref_table, "a");
    }

    #[test]
    fn report_math_and_summary() {
        let report = EvalReport {
            dataset: "d".to_string(),
            outcomes: vec![
                CaseOutcome { id: "ok".into(), verdict: Verdict::Pass, sql: None, attempts: 2, table_recall: 1.0 },
                CaseOutcome {
                    id: "bad".into(),
                    verdict: Verdict::WrongResult,
                    sql: Some("SELECT 1".into()),
                    attempts: 1,
                    table_recall: 0.0,
                },
            ],
        };
        assert_eq!(report.passed(), 1);
        assert_eq!(report.accuracy(), 0.5);
        assert_eq!(report.mean_table_recall(), 0.5);
        assert_eq!(report.repaired(), 1);
        let summary = report.summary();
        assert!(summary.contains("1/2 correct (50%)"));
        assert!(summary.contains("FAIL bad"));
    }
}
