// Page-level scroll with Gesso's floating 6 px bar (no native scrollbar anywhere). From outing-planner-lab.
import { ScrollArea as SA } from "@base-ui/react/scroll-area";
import { ScrollBar } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";

export function FloatingScroll({ className, children }: { className?: string; children: React.ReactNode }) {
  return (
    <SA.Root className={cn("relative min-h-0 overflow-hidden", className)}>
      <SA.Viewport className="size-full outline-none">{children}</SA.Viewport>
      <ScrollBar className="z-40" />
    </SA.Root>
  );
}
