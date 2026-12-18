import { describe, expect, it } from "vitest";
import { suggestChart } from "../autoChart";

describe("suggestChart", () => {
  it("charts a time series as a line", () => {
    const spec = suggestChart({
      columns: ["month", "revenue"],
      rows: [
        ["2024-01", 10],
        ["2024-02", 14],
        ["2024-03", 9],
      ],
    });
    expect(spec?.kind).toBe("line");
    expect(spec?.labels).toEqual(["2024-01", "2024-02", "2024-03"]);
    expect(spec?.series[0]).toEqual({ name: "revenue", data: [10, 14, 9] });
  });

  it("charts categories with one measure as a bar", () => {
    const rows = Array.from({ length: 8 }, (_, i) => [`cat${i}`, i + 1] as [string, number]);
    expect(suggestChart({ columns: ["category", "units"], rows })?.kind).toBe("bar");
  });

  it("uses a pie only for a few positive parts of a whole", () => {
    const few = suggestChart({
      columns: ["status", "orders"],
      rows: [
        ["shipped", 4],
        ["pending", 1],
        ["cancelled", 1],
      ],
    });
    expect(few?.kind).toBe("pie");
    const withZero = suggestChart({
      columns: ["status", "orders"],
      rows: [
        ["shipped", 4],
        ["pending", 0],
      ],
    });
    expect(withZero?.kind).toBe("bar");
  });

  it("reads numeric strings, as decimals arrive from the backend", () => {
    const spec = suggestChart({
      columns: ["country", "total"],
      rows: [
        ["UK", "12.50"],
        ["US", "30"],
      ],
    });
    expect(spec?.series[0].data).toEqual([12.5, 30]);
  });

  it("keeps id columns out of the measures when a real measure exists", () => {
    const spec = suggestChart({
      columns: ["name", "customer_id", "spend"],
      rows: [
        ["Ada", 1, 100],
        ["Ben", 2, 50],
      ],
    });
    expect(spec?.series.map((s) => s.name)).toEqual(["spend"]);
  });

  it("supports several measures up to the limit", () => {
    const spec = suggestChart({
      columns: ["category", "a", "b", "c", "d", "e"],
      rows: [
        ["x", 1, 2, 3, 4, 5],
        ["y", 5, 4, 3, 2, 1],
      ],
    });
    expect(spec?.series).toHaveLength(4);
  });

  it("declines results that are not chart-shaped", () => {
    expect(suggestChart({ columns: ["n"], rows: [[1], [2]] })).toBeNull();
    expect(suggestChart({ columns: ["name", "value"], rows: [["only", 1]] })).toBeNull();
    expect(
      suggestChart({
        columns: ["a", "b"],
        rows: [
          ["x", "y"],
          ["z", "w"],
        ],
      }),
    ).toBeNull();
    expect(
      suggestChart({
        columns: ["n", "m"],
        rows: [
          [1, 2],
          [3, 4],
        ],
      }),
    ).toBeNull();
    // Repeated labels: not one value per category.
    expect(
      suggestChart({
        columns: ["k", "v"],
        rows: [
          ["a", 1],
          ["a", 2],
        ],
      }),
    ).toBeNull();
  });

  it("truncates long category and time results and says so", () => {
    const rows = Array.from({ length: 50 }, (_, i) => [`c${i}`, i] as [string, number]);
    const spec = suggestChart({ columns: ["c", "v"], rows });
    expect(spec?.labels).toHaveLength(30);
    expect(spec?.truncated).toBe(true);
  });
});
