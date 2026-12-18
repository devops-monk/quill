import { describe, expect, it } from "vitest";
import { moveItem } from "../dashboardOrder";

const items = [{ id: "a" }, { id: "b" }, { id: "c" }];

describe("moveItem", () => {
  it("swaps with the neighbour", () => {
    expect(moveItem(items, "b", -1).map((i) => i.id)).toEqual(["b", "a", "c"]);
    expect(moveItem(items, "b", 1).map((i) => i.id)).toEqual(["a", "c", "b"]);
  });

  it("returns the same array at the edges or for unknown ids", () => {
    expect(moveItem(items, "a", -1)).toBe(items);
    expect(moveItem(items, "c", 1)).toBe(items);
    expect(moveItem(items, "zzz", 1)).toBe(items);
  });

  it("does not mutate its input", () => {
    moveItem(items, "a", 1);
    expect(items.map((i) => i.id)).toEqual(["a", "b", "c"]);
  });
});
