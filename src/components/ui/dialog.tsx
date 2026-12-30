import * as React from "react";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { cn } from "@/lib/utils";

export const Dialog = DialogPrimitive.Root;
export const DialogTrigger = DialogPrimitive.Trigger;
export const DialogPortal = DialogPrimitive.Portal;
export const DialogClose = DialogPrimitive.Close;

export const DialogContent = React.forwardRef<
  React.ComponentRef<typeof DialogPrimitive.Content>,
  React.ComponentPropsWithoutRef<typeof DialogPrimitive.Content> & {
    onBackdropClick?: () => void;
    backdropLabel?: string;
  }
>(({ className, children, onBackdropClick, backdropLabel = "关闭窗口", ...props }, ref) => (
  <DialogPortal>
    <button
      type="button"
      tabIndex={-1}
      aria-label={backdropLabel}
      onClick={onBackdropClick}
      className="model-dialog-backdrop fixed inset-0 z-50 border-0 bg-[#1a1612]/30 p-0 backdrop-blur-[5px] animate-in fade-in-0 duration-150 dark:bg-black/66"
    />
    <DialogPrimitive.Content
      ref={ref}
      aria-modal="true"
      aria-describedby={props["aria-describedby"] ?? undefined}
      onInteractOutside={(event) => event.preventDefault()}
      className={cn(
        "fixed left-1/2 top-1/2 z-50 flex max-h-[82vh] w-[calc(100%-32px)] max-w-[440px] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-2xl border border-border-strong/75 bg-popover text-popover-foreground shadow-[var(--shadow-float)] backdrop-blur-md outline-none animate-in fade-in-0 zoom-in-[0.97] duration-150",
        className,
      )}
      {...props}
      aria-labelledby={props["aria-label"] ? undefined : props["aria-labelledby"]}
    >
      {children}
    </DialogPrimitive.Content>
  </DialogPortal>
));
DialogContent.displayName = DialogPrimitive.Content.displayName;

export const DialogHeader = ({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) => (
  <header
    className={cn(
      "model-dialog-header flex shrink-0 items-center justify-between gap-2 border-b border-border/80 px-5 py-3.5",
      className,
    )}
    {...props}
  />
);

export const DialogFooter = ({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) => (
  <footer
    className={cn(
      "model-dialog-footer flex shrink-0 items-center justify-end gap-2 border-t border-border/80 bg-surface-subtle/80 px-5 py-3",
      className,
    )}
    {...props}
  />
);

export const DialogTitle = React.forwardRef<
  React.ComponentRef<typeof DialogPrimitive.Title>,
  React.ComponentPropsWithoutRef<typeof DialogPrimitive.Title>
>(({ className, ...props }, ref) => (
  <DialogPrimitive.Title
    ref={ref}
    className={cn("text-[14px] font-semibold leading-5 text-foreground", className)}
    {...props}
  />
));
DialogTitle.displayName = DialogPrimitive.Title.displayName;
