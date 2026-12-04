import { useEffect, useState } from "react";
import { useBridge, type Bridge } from "@/data";

/** Loads from the bridge in context, and again whenever a setting changes anywhere; undefined until it arrives. */
export function useLoad<T>(load: (b: Bridge) => Promise<T>): [T | undefined, (v: T) => void] {
  const b = useBridge();
  const [v, setV] = useState<T>();
  useEffect(() => {
    let live = true;
    const run = () => load(b).then((x) => live && setV(x));
    run();
    const off = b.onChange(run);
    return () => { live = false; off(); };
  }, [b]); // eslint-disable-line
  return [v, setV];
}
