// Appearance: Auto (follows Windows, live), Light or Dark — remembered. Gesso reads the mode from a class on <html>.
import { useSyncExternalStore } from "react";

export type Appearance = "auto" | "light" | "dark";
const KEY = "vaak:appearance";
const media = () => window.matchMedia("(prefers-color-scheme: dark)");
const subs = new Set<() => void>();

export function readAppearance(): Appearance {
  const v = localStorage.getItem(KEY);
  return v === "light" || v === "dark" ? v : "auto";
}
export function applyAppearance(a: Appearance = readAppearance()) {
  const dark = a === "dark" || (a === "auto" && media().matches);
  document.documentElement.classList.toggle("dark", dark);
  document.documentElement.classList.toggle("light", !dark);
}
export function setAppearance(a: Appearance) { localStorage.setItem(KEY, a); applyAppearance(a); subs.forEach((f) => f()); }
export function watchSystem() { media().addEventListener("change", () => applyAppearance()); }
export function useAppearance(): [Appearance, (a: Appearance) => void] {
  return [useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, readAppearance), setAppearance];
}
