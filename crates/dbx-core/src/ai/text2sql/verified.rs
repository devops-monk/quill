//! Verified-query memory.
//!
//! When a user confirms an answer ("Save as verified") the question and its SQL
//! are stored per connection. On later questions the closest verified queries
//! are shown to the model as worked examples, so it reuses the user's own
//! table choices, joins and business definitions instead of guessing again.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use super::linker::tokenize;

/// Examples shown to the model per question.
pub const MAX_EXAMPLES: usize = 3;
/// Below this token overlap a verified query is not similar enough to help.
const MIN_SIMILARITY: f32 = 0.2;
const MAX_QUESTION_CHARS: usize = 500;
const MAX_SQL_CHARS: usize = 8_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedQuery {
    pub id: String,
    pub connection_id: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub schema: String,
    pub question: String,
    pub sql: String,
    #[serde(default)]
    pub created_at: String,
}

/// Check a verified query before it is stored.
pub fn validate(question: &str, sql: &str) -> Result<(), String> {
    if question.trim().is_empty() {
        return Err("The question cannot be empty.".to_string());
    }
    if sql.trim().is_empty() {
        return Err("The SQL cannot be empty.".to_string());
    }
    if question.chars().count() > MAX_QUESTION_CHARS {
        return Err(format!("The question is too long (max {MAX_QUESTION_CHARS} characters)."));
    }
    if sql.chars().count() > MAX_SQL_CHARS {
        return Err(format!("The SQL is too long (max {MAX_SQL_CHARS} characters)."));
    }
    Ok(())
}

fn token_set(text: &str) -> HashSet<String> {
    tokenize(text).into_iter().collect()
}

/// Jaccard similarity of the two questions' tokens, in `0.0..=1.0`.
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (token_set(a), token_set(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    a.intersection(&b).count() as f32 / a.union(&b).count() as f32
}

/// The verified queries most similar to `question`, best first.
pub fn closest<'a>(question: &str, candidates: &'a [VerifiedQuery], limit: usize) -> Vec<&'a VerifiedQuery> {
    let mut scored: Vec<(f32, &VerifiedQuery)> = candidates
        .iter()
        .map(|candidate| (similarity(question, &candidate.question), candidate))
        .filter(|(score, _)| *score >= MIN_SIMILARITY)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(_, candidate)| candidate).collect()
}

/// Prompt section listing the examples, or an empty string when there are none.
pub fn render_examples(examples: &[&VerifiedQuery]) -> String {
    if examples.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n\nVerified examples (the user confirmed these answers are correct; reuse their tables, joins and definitions when relevant):\n",
    );
    for (index, example) in examples.iter().enumerate() {
        out.push_str(&format!(
            "{}. Question: {}\n   SQL: {}\n",
            index + 1,
            example.question.trim(),
            example.sql.trim()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vq(id: &str, question: &str) -> VerifiedQuery {
        VerifiedQuery {
            id: id.to_string(),
            connection_id: "c1".to_string(),
            database: String::new(),
            schema: String::new(),
            question: question.to_string(),
            sql: format!("SELECT '{id}'"),
            created_at: String::new(),
        }
    }

    #[test]
    fn similar_questions_score_higher_than_unrelated_ones() {
        let close = similarity("top customers by revenue", "show the top customers by revenue last year");
        let far = similarity("top customers by revenue", "list all employees hired in May");
        assert!(close > far);
        assert!(close >= MIN_SIMILARITY);
        assert_eq!(far, 0.0);
    }

    #[test]
    fn closest_orders_by_similarity_and_drops_unrelated() {
        let all = vec![
            vq("a", "list all employees hired in May"),
            vq("b", "top customers by revenue"),
            vq("c", "revenue by customer last year"),
        ];
        let picked = closest("top customers by revenue this year", &all, 2);
        let ids: Vec<&str> = picked.iter().map(|q| q.id.as_str()).collect();
        assert_eq!(ids[0], "b");
        assert!(!ids.contains(&"a"));
    }

    #[test]
    fn empty_inputs_never_match() {
        assert_eq!(similarity("", "anything"), 0.0);
        assert!(closest("x", &[], 3).is_empty());
        assert_eq!(render_examples(&[]), "");
    }

    #[test]
    fn rendered_examples_include_question_and_sql() {
        let q = vq("a", "top customers");
        let text = render_examples(&[&q]);
        assert!(text.contains("Question: top customers"));
        assert!(text.contains("SQL: SELECT 'a'"));
    }

    #[test]
    fn validation_rejects_blank_and_oversized_input() {
        assert!(validate("q", "SELECT 1").is_ok());
        assert!(validate(" ", "SELECT 1").is_err());
        assert!(validate("q", "  ").is_err());
        assert!(validate(&"x".repeat(501), "SELECT 1").is_err());
        assert!(validate("q", &"x".repeat(8_001)).is_err());
    }
}
