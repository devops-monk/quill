import { describe, expect, it } from "vitest";
import type { SchemaIndexStatus } from "@/lib/backend/api";
import { buildIndexRows, formatAge, indexState } from "../schemaIndexStatus";

function status(overrides: Partial<SchemaIndexStatus> = {}): SchemaIndexStatus {
  return { database: "app", schema: "public", totalTables: 10, detailedTables: 10, ageSecs: 30, expiresInSecs: 500, ...overrides };
}

describe("schema index status", () => {
  it("classifies ready, partial and about-to-expire indexes", () => {
    expect(indexState(status())).toBe("ready");
    expect(indexState(status({ detailedTables: 4 }))).toBe("partial");
    expect(indexState(status({ expiresInSecs: 60 }))).toBe("expiring");
    // Expiry wins over partial: the next question will reload it anyway.
    expect(indexState(status({ detailedTables: 4, expiresInSecs: 60 }))).toBe("expiring");
  });

  it("adds a missing row for the current target only when it is not cached", () => {
    const cached = [status()];
    expect(buildIndexRows(cached, { database: "app", schema: "public" })).toHaveLength(1);
    const rows = buildIndexRows(cached, { database: "app", schema: "audit" });
    expect(rows).toHaveLength(2);
    expect(rows[0]).toMatchObject({ schema: "audit", state: "missing", ageSecs: null });
  });

  it("works without a target", () => {
    expect(buildIndexRows([], undefined)).toEqual([]);
  });

  it("formats ages", () => {
    expect(formatAge(3)).toBe("just now");
    expect(formatAge(42)).toBe("42s ago");
    expect(formatAge(125)).toBe("2 min ago");
    expect(formatAge(7300)).toBe("2 h ago");
  });
});
