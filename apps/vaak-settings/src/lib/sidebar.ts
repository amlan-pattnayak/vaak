// The sidebar: open (labels) or collapsed (icons only), remembered. Ctrl+B toggles it, as in most editors.
import { useSyncExternalStore } from "react";

const KEY = "vaak:sidebar";
const subs = new Set<() => void>();
const read = () => localStorage.getItem(KEY) === "collapsed";
export function setCollapsed(v: boolean) { localStorage.setItem(KEY, v ? "collapsed" : "open"); subs.forEach((f) => f()); }
export function useCollapsed(): [boolean, (v: boolean) => void] {
  return [useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, read), setCollapsed];
}
export function installSidebarKey() {
  window.addEventListener("keydown", (e) => {
    if (e.ctrlKey && !e.shiftKey && !e.altKey && e.code === "KeyB") { e.preventDefault(); setCollapsed(!read()); }
  });
}
