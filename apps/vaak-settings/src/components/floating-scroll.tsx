// Page-level scroll with Gesso's floating 6 px bar (no native scrollbar anywhere). From outing-planner-lab.
import { useEffect, useRef } from "react";
import { ScrollArea as SA } from "@base-ui/react/scroll-area";
import { ScrollBar } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";

/** `resetKey`: back to the top whenever it changes (a new page or sub-page starts at its top). */
export function FloatingScroll({ className, resetKey, children }: { className?: string; resetKey?: string; children: React.ReactNode }) {
  const viewport = useRef<HTMLDivElement>(null);
  useEffect(() => { viewport.current?.scrollTo({ top: 0 }); }, [resetKey]);
  return (
    <SA.Root className={cn("relative min-h-0 overflow-hidden", className)}>
      <SA.Viewport ref={viewport} className="page-viewport size-full outline-none">{children}</SA.Viewport>
      <ScrollBar className="z-40" />
    </SA.Root>
  );
}
