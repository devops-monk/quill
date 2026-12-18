/**
 * Picks a sensible chart for a query result, or none.
 *
 * The rules are deliberately conservative: a wrong chart is worse than no
 * chart. A result is charted only when it has one label-like column (dates or
 * categories) and at least one numeric measure, and is small enough to read.
 */

export type ChartCell = string | number | boolean | null;

export interface ChartInput {
  columns: readonly string[];
  rows: readonly (readonly ChartCell[])[];
}

export type ChartKind = "bar" | "line" | "pie";

export interface ChartSeries {
  name: string;
  data: (number | null)[];
}

export interface ChartSpec {
  kind: ChartKind;
  labelColumn: string;
  labels: string[];
  series: ChartSeries[];
  /** True when rows were cut to fit the chart. */
  truncated: boolean;
}

export const MIN_CHART_ROWS = 2;
export const MAX_BAR_ROWS = 30;
export const MAX_LINE_ROWS = 400;
export const MAX_PIE_ROWS = 5;
export const MAX_SERIES = 4;

type ColumnKind = "numeric" | "temporal" | "category";

const TEMPORAL = /^\d{4}-\d{2}(-\d{2})?([ T]\d{2}:\d{2}(:\d{2})?(\.\d+)?(Z|[+-]\d{2}:?\d{2})?)?$|^\d{4}$/;
const ID_LIKE = /(^|_)id$|^id$|uuid|guid/i;

function toNumber(value: ChartCell): number | null {
  if (value === null || typeof value === "boolean") return null;
  if (typeof value === "number") return Number.isFinite(value) ? value : null;
  const text = value.trim();
  if (!text) return null;
  const parsed = Number(text);
  return Number.isFinite(parsed) ? parsed : null;
}

function columnKind(rows: ChartInput["rows"], index: number): ColumnKind | null {
  let numeric = 0;
  let temporal = 0;
  let filled = 0;
  for (const row of rows) {
    const value = row[index];
    if (value === null || value === undefined) continue;
    filled += 1;
    if (typeof value === "number" || (typeof value === "string" && toNumber(value) !== null && !TEMPORAL.test(value.trim()))) numeric += 1;
    else if (typeof value === "string" && TEMPORAL.test(value.trim())) temporal += 1;
  }
  if (filled === 0) return null;
  if (numeric === filled) return "numeric";
  if (temporal === filled) return "temporal";
  return "category";
}

export function suggestChart(input: ChartInput): ChartSpec | null {
  const { columns, rows } = input;
  if (columns.length < 2 || rows.length < MIN_CHART_ROWS) return null;

  const kinds = columns.map((_, index) => columnKind(rows, index));
  const numericIndexes = kinds.flatMap((kind, index) => (kind === "numeric" ? [index] : []));
  const labelIndex = kinds.findIndex((kind) => kind === "temporal") >= 0 ? kinds.findIndex((kind) => kind === "temporal") : kinds.findIndex((kind) => kind === "category");
  if (labelIndex < 0 || !numericIndexes.length) return null;

  // Identifiers are numbers but not measures; keep them only if nothing else is left.
  const measures = numericIndexes.filter((index) => !ID_LIKE.test(columns[index]));
  const valueIndexes = (measures.length ? measures : numericIndexes).slice(0, MAX_SERIES);

  const isTime = kinds[labelIndex] === "temporal";
  const limit = isTime ? MAX_LINE_ROWS : MAX_BAR_ROWS;
  if (!isTime) {
    const distinct = new Set(rows.map((row) => String(row[labelIndex]))).size;
    // Many repeated labels mean the result is not one value per category.
    if (distinct < rows.length) return null;
  }

  const used = rows.slice(0, limit);
  let kind: ChartKind = isTime ? "line" : "bar";
  const labels = used.map((row) => String(row[labelIndex] ?? ""));
  const series = valueIndexes.map((index) => ({ name: columns[index], data: used.map((row) => toNumber(row[index])) }));

  const onlyPositive = series.length === 1 && series[0].data.every((value) => value !== null && value > 0);
  if (!isTime && onlyPositive && used.length <= MAX_PIE_ROWS) kind = "pie";

  return { kind, labelColumn: columns[labelIndex], labels, series, truncated: rows.length > used.length };
}
