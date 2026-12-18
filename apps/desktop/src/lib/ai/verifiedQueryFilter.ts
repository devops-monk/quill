import type { VerifiedQuery } from "@/lib/backend/api";

/** Case-insensitive match of every search word against the question or SQL. */
export function filterVerifiedQueries(queries: readonly VerifiedQuery[], search: string): VerifiedQuery[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [...queries];
  return queries.filter((query) => {
    const haystack = `${query.question}\n${query.sql}`.toLowerCase();
    return words.every((word) => haystack.includes(word));
  });
}

/** Newest first; entries without a timestamp sort last. */
export function sortVerifiedQueries(queries: readonly VerifiedQuery[]): VerifiedQuery[] {
  return [...queries].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}
