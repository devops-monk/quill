import { describe, expect, it } from "vitest";
import type { VerifiedQuery } from "@/lib/backend/api";
import { filterVerifiedQueries, sortVerifiedQueries } from "../verifiedQueryFilter";

function vq(id: string, question: string, sql: string, createdAt = ""): VerifiedQuery {
  return { id, connectionId: "c1", database: "", schema: "", question, sql, createdAt };
}

describe("verified query list helpers", () => {
  const all = [vq("a", "Top customers by revenue", "SELECT name FROM customers", "2026-01-02"), vq("b", "Orders in March", "SELECT COUNT(*) FROM orders", "2026-03-01"), vq("c", "Unfinished", "SELECT 1")];

  it("returns everything for an empty search", () => {
    expect(filterVerifiedQueries(all, "  ")).toHaveLength(3);
  });

  it("matches question or SQL text, all words, ignoring case", () => {
    expect(filterVerifiedQueries(all, "REVENUE").map((q) => q.id)).toEqual(["a"]);
    expect(filterVerifiedQueries(all, "count orders").map((q) => q.id)).toEqual(["b"]);
    expect(filterVerifiedQueries(all, "customers nothing")).toEqual([]);
  });

  it("sorts newest first with undated entries last", () => {
    expect(sortVerifiedQueries(all).map((q) => q.id)).toEqual(["b", "a", "c"]);
  });
});
