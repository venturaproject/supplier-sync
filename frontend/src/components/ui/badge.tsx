import type { HTMLAttributes } from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "../../lib/utils";

const badgeStyles = cva(
  "bo-badge inline-flex w-fit shrink-0 items-center gap-1 rounded-md border px-2 py-0.5 text-xs font-medium leading-none",
  {
    variants: {
      variant: {
        default: "border-zinc-900 bg-zinc-900 text-zinc-50",
        secondary: "border-zinc-200 bg-zinc-100 text-zinc-700",
        outline: "border-zinc-200 bg-transparent text-zinc-700",
        success: "border-emerald-200 bg-emerald-50 text-emerald-700",
        muted: "border-zinc-200 bg-zinc-50 text-zinc-600",
        warning: "border-amber-200 bg-amber-50 text-amber-800",
        destructive: "border-rose-200 bg-rose-50 text-rose-700",
      },
    },
    defaultVariants: { variant: "secondary" },
  },
);

export function Badge({
  className,
  variant,
  ...props
}: HTMLAttributes<HTMLSpanElement> & VariantProps<typeof badgeStyles>) {
  return <span className={cn(badgeStyles({ variant }), className)} data-variant={variant ?? "secondary"} {...props} />;
}
