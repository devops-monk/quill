/** Move the item with `id` one place earlier (-1) or later (+1). Returns the same array when nothing moves. */
export function moveItem<T extends { id: string }>(items: readonly T[], id: string, offset: -1 | 1): T[] {
  const index = items.findIndex((item) => item.id === id);
  const target = index + offset;
  if (index < 0 || target < 0 || target >= items.length) return items as T[];
  const next = [...items];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}
