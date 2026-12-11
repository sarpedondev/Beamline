import * as React from "react";
import { cn } from "../../lib/utils";

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: "default" | "secondary" | "ghost" | "danger" | "active";
  size?: "xs" | "sm" | "md" | "icon";
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant = "secondary", size = "sm", ...props }, ref) => {
    const variants: Record<NonNullable<ButtonProps["variant"]>, string> = {
      default:
        "bg-zinc-100 text-zinc-950 hover:bg-white border border-zinc-200",
      secondary:
        "bg-zinc-900 text-zinc-200 hover:bg-zinc-800 border border-zinc-800 hover:border-zinc-700",
      ghost:
        "bg-transparent text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800/60 border border-transparent",
      active:
        "bg-amber-500/15 text-amber-300 border border-amber-500/40 hover:bg-amber-500/20",
      danger:
        "bg-red-500/15 text-red-400 border border-red-500/40 hover:bg-red-500/25",
    };

    const sizes: Record<NonNullable<ButtonProps["size"]>, string> = {
      xs: "h-6 px-2 text-[11px] rounded",
      sm: "h-7 px-2.5 text-xs rounded-md",
      md: "h-8 px-3 text-xs rounded-md",
      icon: "h-7 w-7 rounded-md p-0",
    };

    return (
      <button
        ref={ref}
        className={cn(
          "inline-flex items-center justify-center gap-1.5 font-medium transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-zinc-400 disabled:pointer-events-none disabled:opacity-40 cursor-pointer",
          variants[variant],
          sizes[size],
          className,
        )}
        {...props}
      />
    );
  },
);
Button.displayName = "Button";
