import * as React from "react";
import * as SliderPrimitive from "@radix-ui/react-slider";
import { cn } from "../../lib/utils";

interface SliderProps
  extends React.ComponentPropsWithoutRef<typeof SliderPrimitive.Root> {
  accent?: "zinc" | "amber" | "cyan";
}

export const Slider = React.forwardRef<
  React.ComponentRef<typeof SliderPrimitive.Root>,
  SliderProps
>(({ className, accent = "zinc", ...props }, ref) => {
  const rangeColor =
    accent === "amber"
      ? "bg-amber-400"
      : accent === "cyan"
        ? "bg-cyan-400"
        : "bg-zinc-200";

  return (
    <SliderPrimitive.Root
      ref={ref}
      className={cn(
        "relative flex w-full touch-none select-none items-center py-1.5 cursor-pointer",
        className,
      )}
      {...props}
    >
      <SliderPrimitive.Track className="relative h-1 w-full grow overflow-hidden rounded-full bg-zinc-800">
        <SliderPrimitive.Range className={cn("absolute h-full", rangeColor)} />
      </SliderPrimitive.Track>
      <SliderPrimitive.Thumb className="block h-3 w-3 rounded-full border border-zinc-950 bg-zinc-100 shadow transition-transform hover:scale-110 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-zinc-400" />
    </SliderPrimitive.Root>
  );
});
Slider.displayName = "Slider";
