import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const buttonVariants = cva(
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-lg text-[13px] font-medium transition-[color,background-color,border-color,box-shadow,transform,opacity] duration-150 ease-[var(--ease-tactile)] outline-none select-none active:scale-[0.975] focus-visible:ring-[3px] focus-visible:ring-ring/30 disabled:pointer-events-none disabled:active:scale-100 [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default:
          "bg-primary text-primary-foreground shadow-[inset_0_1px_0_rgba(255,255,255,0.14),0_1px_2px_rgba(28,22,16,0.18)] hover:bg-primary-hover hover:shadow-[inset_0_1px_0_rgba(255,255,255,0.18),0_2px_5px_rgba(28,22,16,0.22)] dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.45),0_1px_2px_rgba(0,0,0,0.38)] disabled:bg-[#f0eee9] disabled:text-[#a49e96] disabled:shadow-none dark:disabled:bg-[#2a2724] dark:disabled:text-[#6f6962]",
        secondary:
          "bg-secondary text-secondary-foreground border border-border shadow-[var(--shadow-control)] hover:bg-[rgba(60,48,35,0.085)] hover:border-border-strong hover:shadow-[var(--shadow-control-hover)] dark:hover:bg-[rgba(255,244,230,0.11)] disabled:opacity-45 disabled:shadow-none",
        outline:
          "bg-card text-foreground border border-input shadow-[var(--shadow-control)] hover:bg-accent/70 hover:border-border-strong hover:shadow-[var(--shadow-control-hover)] disabled:opacity-45 disabled:shadow-none",
        soft:
          "bg-primary-soft text-foreground hover:bg-[rgba(60,48,35,0.10)] dark:hover:bg-[rgba(255,244,230,0.12)] disabled:opacity-45",
        ghost:
          "bg-transparent text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-40",
        destructive:
          "bg-destructive text-destructive-foreground shadow-[inset_0_1px_0_rgba(255,255,255,0.18),0_1px_2px_rgba(140,30,24,0.24)] hover:bg-destructive/92 disabled:opacity-45 disabled:shadow-none",
      },
      size: {
        default: "h-[34px] px-3.5",
        sm: "h-7 rounded-[7px] px-2.5 text-xs",
        lg: "h-9 px-4 text-[13px]",
        icon: "size-7 rounded-[7px] p-0",
        "icon-sm": "size-6 rounded-[6px] p-0",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  },
);

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean;
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, asChild = false, type = "button", ...props }, ref) => {
    const Comp = asChild ? Slot : "button";
    return (
      <Comp
        ref={ref}
        type={asChild ? undefined : type}
        className={cn(buttonVariants({ variant, size, className }))}
        {...props}
      />
    );
  },
);
Button.displayName = "Button";

export { buttonVariants };
