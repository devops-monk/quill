# Text2SQL evals

Each dataset is a JSON file: a fixture SQLite database (`setup_sql`) and
questions with a gold SQL. A case passes when the SQL the Ask pipeline returns
produces the **same result set** as the gold SQL (execution accuracy), so
different but equivalent queries still pass. Set `"ordered": true` when the
question asks for a ranking and row order matters.

The pipeline under test is `ai::text2sql::ask::answer_question`: schema
linking, prompt, JSON parse, read-only proof and the one-shot repair loop.

## Run

Offline (runs in CI, no model needed; checks the harness itself):

    cargo test -p dbx-core --test text2sql_eval

Live, against a real model (costs tokens, prints per-case failures):

    QUILL_EVAL_API_KEY=... cargo test -p dbx-core --test text2sql_eval live_eval -- --ignored --nocapture

Optional variables: `QUILL_EVAL_PROVIDER` (default `anthropic`),
`QUILL_EVAL_MODEL` (default `claude-sonnet-5-5`), `QUILL_EVAL_ENDPOINT`,
`QUILL_EVAL_MIN_ACCURACY` (fail below this fraction, e.g. `0.85`).

## Reading a report

    shop: 12/14 correct (86%), table recall 96%, 1 needed repair
      FAIL us-customer-spend: WrongResult
           SELECT ...

- **correct**: execution accuracy.
- **table recall**: share of the gold query's tables the answer also used. Low
  recall with good accuracy usually means an equivalent query; low recall with
  low accuracy points at schema linking.
- **needed repair**: cases where the first reply was unusable or unsafe.

## Adding cases

Append to `cases` in an existing dataset, or add a new `*.json` and a test that
loads it. The gold SQL is executed when the dataset runs, so a broken gold query
fails loudly. Keep fixtures small and deterministic.
