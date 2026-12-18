import type { SchemaIndexStatus } from "@/lib/backend/api";

export type IndexState = "ready" | "partial" | "expiring" | "missing";

/** Seconds before expiry at which an index is flagged as about to go stale. */
export const EXPIRING_SOON_SECS = 120;

export interface IndexRow {
  key: string;
  database: string;
  schema: string;
  state: IndexState;
  total: number;
  detailed: number;
  ageSecs: number | null;
}

export function indexState(status: SchemaIndexStatus): Exclude<IndexState, "missing"> {
  if (status.expiresInSecs <= EXPIRING_SOON_SECS) return "expiring";
  if (status.detailedTables < status.totalTables) return "partial";
  return "ready";
}

/** Rows for the cached schemas, plus a "missing" row for the current target when it is not cached. */
export function buildIndexRows(statuses: readonly SchemaIndexStatus[], target?: { database: string; schema: string }): IndexRow[] {
  const rows: IndexRow[] = statuses.map((status) => ({
    key: `${status.database}\u0000${status.schema}`,
    database: status.database,
    schema: status.schema,
    state: indexState(status),
    total: status.totalTables,
    detailed: status.detailedTables,
    ageSecs: status.ageSecs,
  }));
  if (target && !statuses.some((status) => status.database === target.database && status.schema === target.schema)) {
    rows.unshift({ key: `${target.database}\u0000${target.schema}`, database: target.database, schema: target.schema, state: "missing", total: 0, detailed: 0, ageSecs: null });
  }
  return rows;
}

export function formatAge(secs: number): string {
  if (secs < 10) return "just now";
  if (secs < 60) return `${secs}s ago`;
  const minutes = Math.floor(secs / 60);
  return minutes < 60 ? `${minutes} min ago` : `${Math.floor(minutes / 60)} h ago`;
}

export const STATE_LABELS: Record<IndexState, string> = {
  ready: "Indexed",
  partial: "Partly indexed",
  expiring: "Refresh soon",
  missing: "Not indexed",
};
