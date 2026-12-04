// Mock-up only: which of the two candidate directions to show, from ?d=tally|headline. Not a product setting.
export type Direction = "tally" | "headline";
const q = new URLSearchParams(location.search);
export const direction: Direction = q.get("d") === "headline" ? "headline" : "tally";
export const view = q.get("view"); // "pill" shows the pill review sheet
