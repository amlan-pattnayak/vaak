export type Direction = "tally" | "headline";
const q = new URLSearchParams(location.search);
// Tally is the locked direction (DESIGN.md §2).
export const direction: Direction = "tally";
export const view = q.get("view"); // "pill" shows the pill review sheet
