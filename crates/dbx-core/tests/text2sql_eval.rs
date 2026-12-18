//! Text2SQL evaluation runs.
//!
//! `scripted_*` tests run offline in CI: they prove the harness scores right
//! answers, wrong answers and unsafe answers correctly. `live_eval` calls a
//! real model and is ignored by default:
//!
//! ```text
//! QUILL_EVAL_API_KEY=... cargo test -p dbx-core --test text2sql_eval live_eval -- --ignored --nocapture
//! ```
//!
//! Optional: `QUILL_EVAL_PROVIDER` (default `anthropic`), `QUILL_EVAL_MODEL`
//! (default `claude-sonnet-5-5`), `QUILL_EVAL_ENDPOINT`, `QUILL_EVAL_MIN_ACCURACY`
//! (fail the run below this fraction, default 0).

use std::collections::HashMap;

use dbx_core::ai::text2sql::ask::{Completer, ProviderCompleter};
use dbx_core::ai::text2sql::eval::{run_dataset, EvalDataset, Verdict};
use dbx_core::ai::{AiCompletionRequest, AiConfig};

const SHOP: &str = include_str!("../evals/text2sql/shop.json");

fn dataset() -> EvalDataset {
    serde_json::from_str(SHOP).expect("shop.json parses")
}

fn config() -> AiConfig {
    serde_json::from_value(serde_json::json!({"provider": "anthropic"})).unwrap()
}

/// Replies with a fixed SQL per question, found in the first user message.
struct Scripted {
    sql_by_question: HashMap<String, String>,
}

impl Completer for Scripted {
    async fn complete(&self, request: &AiCompletionRequest) -> Result<String, String> {
        let question = &request.messages[0].content;
        let sql = self.sql_by_question.get(question).ok_or("no scripted answer")?;
        Ok(serde_json::json!({ "sql": sql, "explanation": "scripted" }).to_string())
    }
}

#[tokio::test]
async fn scripted_gold_answers_score_100_percent() {
    let dataset = dataset();
    let completer =
        Scripted { sql_by_question: dataset.cases.iter().map(|c| (c.question.clone(), c.gold_sql.clone())).collect() };
    let report = run_dataset(&completer, &config(), &dataset, &[]).await.unwrap();
    assert!(report.accuracy() == 1.0, "{}", report.summary());
    assert!(report.mean_table_recall() == 1.0);
    assert_eq!(report.repaired(), 0);
}

#[tokio::test]
async fn scripted_wrong_and_broken_answers_are_scored_as_failures() {
    let dataset = dataset();
    let wrong = [
        ("count-customers", "SELECT COUNT(*) FROM orders"),
        ("us-customers", "SELECT nope FROM customers"),
        ("cancelled-orders", "DELETE FROM orders"),
    ];
    let completer = Scripted {
        sql_by_question: dataset
            .cases
            .iter()
            .map(|c| {
                let sql = wrong.iter().find(|(id, _)| *id == c.id).map(|(_, s)| s.to_string());
                (c.question.clone(), sql.unwrap_or_else(|| c.gold_sql.clone()))
            })
            .collect(),
    };
    let report = run_dataset(&completer, &config(), &dataset, &[]).await.unwrap();
    let verdict = |id: &str| report.outcomes.iter().find(|o| o.id == id).unwrap().verdict.clone();

    assert_eq!(verdict("count-customers"), Verdict::WrongResult);
    assert!(matches!(verdict("us-customers"), Verdict::ExecError(_)));
    // A write is refused by the read-only proof, twice, so there is no answer.
    assert!(matches!(verdict("cancelled-orders"), Verdict::NoAnswer(_)));
    assert_eq!(report.passed(), dataset.cases.len() - 3, "{}", report.summary());
}

#[tokio::test]
#[ignore = "calls a real model; see the file header"]
async fn live_eval() {
    let api_key = std::env::var("QUILL_EVAL_API_KEY").expect("set QUILL_EVAL_API_KEY");
    let config: AiConfig = serde_json::from_value(serde_json::json!({
        "provider": std::env::var("QUILL_EVAL_PROVIDER").unwrap_or_else(|_| "anthropic".into()),
        "apiKey": api_key,
        "model": std::env::var("QUILL_EVAL_MODEL").unwrap_or_else(|_| "claude-sonnet-5-5".into()),
        "endpoint": std::env::var("QUILL_EVAL_ENDPOINT").unwrap_or_default(),
    }))
    .expect("config");

    let report = run_dataset(&ProviderCompleter, &config, &dataset(), &[]).await.unwrap();
    println!("{}", report.summary());

    let minimum: f32 = std::env::var("QUILL_EVAL_MIN_ACCURACY").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    assert!(report.accuracy() >= minimum, "accuracy {:.2} is below {minimum:.2}", report.accuracy());
}
