import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import {
  AlertCircle,
  ArrowLeftFromLine,
  ArrowRight,
  Check,
  ChevronDown,
  CircleAlert,
  Cpu,
  Eye,
  EyeOff,
  History,
  Info,
  Keyboard,
  Loader2,
  Maximize2,
  Menu,
  Minimize2,
  Minus,
  Monitor,
  Moon,
  Network,
  Pin,
  Plus,
  RotateCw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import type { SettingsProviderId } from "../lib/providerTypes";
import { type ThemeMode, clampFontSize, nativeInvoke } from "../hooks/useUserPreferences";
import {
  type SettingsProvider,
  type ModelChoice,
  PROVIDER_IMAGE_ICONS,
  containsCjk,
  withCustomProviderIdentity,
  settingsProvider,
} from "../lib/providerCatalog";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

// GitHub mark from Simple Icons 16.28.0 (CC0-1.0).
const GITHUB_ICON_PATH =
  "M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12";

export function ProviderIcon({
  provider,
  size = "default",
}: {
  provider: { id: string; mark: string };
  size?: "xs" | "sm" | "default";
}) {
  const imageIcon = PROVIDER_IMAGE_ICONS[provider.id as SettingsProviderId];
  const boxSize =
    size === "xs"
      ? "size-[18px] rounded-[6px]"
      : size === "sm"
        ? "size-[22px] rounded-[7px]"
        : "size-6 rounded-lg";
  const imgSize = size === "xs" ? "size-3" : size === "sm" ? "size-3.5" : "size-4";
  const textSize = size === "xs" ? "text-[10px]" : "text-[11px]";

  if (imageIcon) {
    return (
      <span
        className={cn(
          "provider-mark provider-brand-mark inline-grid shrink-0 place-items-center overflow-hidden border border-border/80 bg-[#fffdf9] shadow-[0_1px_1px_rgba(48,36,24,0.04)]",
          boxSize,
          imageIcon.className,
        )}
        aria-hidden="true"
      >
        <img
          className={cn("provider-brand-image block object-contain", imgSize)}
          src={imageIcon.src}
          alt=""
        />
      </span>
    );
  }
  return (
    <span
      className={cn(
        "provider-mark provider-custom-mark inline-grid shrink-0 place-items-center border border-border bg-surface-subtle font-semibold text-foreground shadow-[0_1px_1px_rgba(0,0,0,0.03)]",
        boxSize,
        textSize,
      )}
      aria-hidden="true"
    >
      {provider.mark}
    </span>
  );
}

export function useDialogLifecycle(
  open: boolean,
  onClose: () => void,
  initialFocusRef: RefObject<HTMLElement | null>,
  restoreFocusRef?: RefObject<HTMLElement | null>,
) {
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!open) return;
    const focusFrame = window.requestAnimationFrame(() => initialFocusRef.current?.focus());
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) onCloseRef.current();
    };
    document.addEventListener("keydown", closeOnEscape);
    return () => {
      window.cancelAnimationFrame(focusFrame);
      document.removeEventListener("keydown", closeOnEscape);
      if (restoreFocusRef) window.requestAnimationFrame(() => restoreFocusRef.current?.focus());
    };
  }, [open, initialFocusRef, restoreFocusRef]);
}

export function ApiKeyInput({
  id,
  value,
  onChange,
  placeholder = "",
  required = false,
}: {
  id: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  required?: boolean;
}) {
  const [visible, setVisible] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  return (
    <div className="api-key-input-wrap relative flex items-center">
      <Input
        ref={inputRef}
        autoComplete="off"
        id={id}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        type={visible ? "text" : "password"}
        placeholder={placeholder}
        required={required}
        className={cn(
          "font-mono text-[12.5px] tracking-[0.01em] placeholder:font-sans placeholder:text-[13px] placeholder:tracking-normal",
          value ? "pr-14" : "pr-8",
        )}
      />
      <div className="absolute right-1.5 flex items-center gap-0.5">
        {value && (
          <button
            type="button"
            className="api-key-clear inline-grid size-6 place-items-center rounded-[6px] text-muted-foreground/75 transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35"
            onClick={() => {
              onChange("");
              inputRef.current?.focus();
            }}
            aria-label="清空 API Key"
            title="清空"
          >
            <X className="size-3" strokeWidth={1.75} aria-hidden="true" />
          </button>
        )}
        <button
          type="button"
          className="api-key-toggle inline-grid size-6 place-items-center rounded-[6px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35"
          onClick={() => setVisible((current) => !current)}
          aria-label={visible ? "隐藏 API Key" : "显示 API Key"}
          aria-pressed={visible}
          title={visible ? "隐藏 API Key" : "显示 API Key"}
        >
          {visible ? <EyeOff className="size-3.5" strokeWidth={1.5} /> : <Eye className="size-3.5" strokeWidth={1.5} />}
        </button>
      </div>
    </div>
  );
}

export function ModelPicker({
  value,
  choices,
  onChange,
  ariaLabel,
  disabled = false,
  align = "left",
  side = "bottom",
  variant = "outline",
}: {
  value: string | null;
  choices: ModelChoice[];
  onChange: (choice: ModelChoice) => void;
  ariaLabel: string;
  disabled?: boolean;
  align?: "left" | "right";
  side?: "top" | "bottom";
  variant?: "outline" | "ghost";
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const optionRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const selectedChoice = choices.find((choice) => choice.id === value) ?? null;
  const providerForChoice = (choice: ModelChoice) => {
    const provider = settingsProvider(choice.providerId);
    return provider ? withCustomProviderIdentity(provider, choice.vendor) : provider;
  };
  const selectedProvider = selectedChoice ? providerForChoice(selectedChoice) : null;
  const isDisabled = disabled || choices.length === 0;
  const showSearch = choices.length >= 6;
  const normalizedQuery = query.trim().toLowerCase();
  const filteredChoices = normalizedQuery
    ? choices.filter((choice) => {
        const provider = providerForChoice(choice);
        const label = `${choice.model} ${provider?.vendor ?? choice.vendor}`.toLowerCase();
        return label.includes(normalizedQuery);
      })
    : choices;

  useEffect(() => {
    if (!open) {
      setQuery("");
      return;
    }
    const selectedIdx = filteredChoices.findIndex((choice) => choice.id === value);
    setActiveIndex(selectedIdx >= 0 ? selectedIdx : 0);
  }, [open]);

  useEffect(() => {
    if (activeIndex >= filteredChoices.length) {
      setActiveIndex(Math.max(0, filteredChoices.length - 1));
    }
  }, [activeIndex, filteredChoices.length]);

  useEffect(() => {
    if (!open) return;
    optionRefs.current[activeIndex]?.scrollIntoView?.({ block: "nearest" });
  }, [open, activeIndex]);

  function selectChoice(choice: ModelChoice) {
    onChange(choice);
    setOpen(false);
    triggerRef.current?.focus();
  }

  function handleMenuKeyDown(event: React.KeyboardEvent) {
    if (!filteredChoices.length) {
      if (event.key === "Escape") {
        event.preventDefault();
        if (query) setQuery("");
        else {
          setOpen(false);
          triggerRef.current?.focus();
        }
      }
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActiveIndex((index) => (index + 1) % filteredChoices.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActiveIndex((index) => (index - 1 + filteredChoices.length) % filteredChoices.length);
    } else if (event.key === "Home") {
      event.preventDefault();
      setActiveIndex(0);
    } else if (event.key === "End") {
      event.preventDefault();
      setActiveIndex(filteredChoices.length - 1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const target = filteredChoices[activeIndex];
      if (target) selectChoice(target);
    } else if (event.key === "Escape") {
      event.preventDefault();
      if (query) setQuery("");
      else {
        setOpen(false);
        triggerRef.current?.focus();
      }
    }
  }

  return (
    <Popover open={open} onOpenChange={(nextOpen) => { if (!isDisabled) setOpen(nextOpen); }}>
      <div className={cn("model-picker relative min-w-0", open && "is-open")}>
        <PopoverTrigger asChild>
          <button
            ref={triggerRef}
            className={cn(
              "model-picker-trigger inline-flex max-w-full items-center gap-2 text-left transition-[color,background-color,border-color,box-shadow,transform] duration-150 ease-[var(--ease-tactile)] active:scale-[0.985] focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/28 disabled:cursor-not-allowed disabled:opacity-50 disabled:active:scale-100",
              variant === "ghost"
                ? cn(
                    "h-7 rounded-[7px] px-2 text-xs text-muted-foreground hover:bg-accent hover:text-foreground",
                    open && "bg-accent text-foreground",
                  )
                : cn(
                    "h-[34px] rounded-lg border border-input bg-card px-2.5 text-[13px] text-foreground shadow-[var(--shadow-control)] hover:border-border-strong hover:shadow-[var(--shadow-control-hover)]",
                    open && "border-foreground/40 ring-[3px] ring-ring/20",
                  ),
            )}
            type="button"
            aria-label={ariaLabel}
            aria-haspopup="listbox"
            aria-expanded={open}
            disabled={isDisabled}
            onKeyDown={(event) => {
              if (isDisabled) return;
              if (!open && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
                event.preventDefault();
                setOpen(true);
              }
            }}
          >
            {selectedProvider ? (
              <ProviderIcon provider={selectedProvider} size={variant === "ghost" ? "xs" : "sm"} />
            ) : (
              <span
                className="model-picker-placeholder-icon inline-grid size-[18px] shrink-0 place-items-center rounded-[6px] bg-muted text-muted-foreground"
                aria-hidden="true"
              >
                <Cpu className="size-3" strokeWidth={1.5} />
              </span>
            )}
            <span className="model-picker-value min-w-0 flex-1 truncate">
              {selectedChoice && selectedProvider ? (
                <strong
                  className={cn(
                    "truncate font-medium",
                    variant === "ghost" ? "text-xs text-foreground" : "text-[13px] text-foreground",
                  )}
                >
                  {selectedChoice.model}
                  <span className="font-normal text-muted-foreground">/{selectedProvider.vendor}</span>
                </strong>
              ) : (
                <strong className="truncate text-xs font-normal text-muted-foreground">未设置默认模型</strong>
              )}
            </span>
            <ChevronDown
              className={cn(
                "size-3.5 shrink-0 text-muted-foreground transition-transform duration-150 ease-[var(--ease-spring)]",
                open && "rotate-180 text-foreground",
              )}
              strokeWidth={1.5}
              aria-hidden="true"
            />
          </button>
        </PopoverTrigger>
        <PopoverContent
          align={align === "right" ? "end" : "start"}
          side={side}
          sideOffset={6}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            if (showSearch) searchInputRef.current?.focus();
          }}
          onKeyDown={handleMenuKeyDown}
          className="model-picker-menu flex max-h-[280px] w-[min(308px,calc(100vw-32px))] flex-col p-1.5"
          role="listbox"
          aria-label={ariaLabel}
        >
          {showSearch && (
            <div className="relative mb-1.5 flex shrink-0 items-center">
              <SearchIcon className="pointer-events-none absolute left-2.5 size-3.5 text-muted-foreground/80" />
              <input
                ref={searchInputRef}
                type="text"
                value={query}
                onChange={(event) => {
                  setQuery(event.target.value);
                  setActiveIndex(0);
                }}
                placeholder="筛选模型或供应商…"
                aria-label="筛选模型"
                className="h-7 w-full rounded-lg border border-border bg-surface-subtle/90 pl-8 pr-7 text-xs text-foreground placeholder:text-muted-foreground/60 focus:border-foreground/35 focus:bg-card focus:outline-none"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => {
                    setQuery("");
                    searchInputRef.current?.focus();
                  }}
                  aria-label="清空模型筛选"
                  className="absolute right-1 inline-grid size-5 place-items-center rounded-[5px] text-muted-foreground hover:bg-accent hover:text-foreground"
                >
                  <X className="size-3" strokeWidth={1.75} aria-hidden="true" />
                </button>
              )}
            </div>
          )}
          <div className="grid flex-1 gap-0.5 overflow-y-auto">
            {filteredChoices.length > 0 ? (
              filteredChoices.map((choice, index) => {
                const provider = providerForChoice(choice);
                if (!provider) return null;
                const selected = choice.id === value;
                const active = index === activeIndex;
                return (
                  <button
                    ref={(element) => { optionRefs.current[index] = element; }}
                    className={cn(
                      "model-picker-option flex min-h-[34px] w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left text-[13px] text-popover-foreground transition-colors duration-100 focus-visible:outline-none",
                      selected && "is-selected bg-primary-soft text-foreground",
                      active && !selected && "bg-accent text-foreground",
                      !selected && !active && "hover:bg-accent/80",
                    )}
                    type="button"
                    role="option"
                    aria-selected={selected}
                    key={choice.id}
                    onMouseEnter={() => setActiveIndex(index)}
                    onClick={() => selectChoice(choice)}
                  >
                    <ProviderIcon provider={provider} size="xs" />
                    <span className="min-w-0 flex-1 truncate">
                      <strong className="block truncate text-[12.5px] font-medium text-foreground">
                        {choice.model}
                        <span className="font-normal text-muted-foreground">/{provider.vendor}</span>
                      </strong>
                    </span>
                    {selected && (
                      <Check className="size-3.5 shrink-0 text-foreground" strokeWidth={2} aria-hidden="true" />
                    )}
                  </button>
                );
              })
            ) : (
              <p className="px-3 py-5 text-center text-xs text-muted-foreground">未找到匹配的模型</p>
            )}
          </div>
        </PopoverContent>
      </div>
    </Popover>
  );
}

export function InlineSelect({
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
  showCheck = true,
  portal = true,
  className,
}: {
  value: string;
  options: string[];
  onChange: (value: string) => void;
  ariaLabel: string;
  disabled?: boolean;
  showCheck?: boolean;
  portal?: boolean;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const optionRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const typeAheadBuffer = useRef("");
  const typeAheadTimer = useRef<number | null>(null);
  const listId = useId();
  const selectedIndex = Math.max(0, options.indexOf(value));
  const isDisabled = disabled || options.length === 0;

  useEffect(() => () => {
    if (typeAheadTimer.current !== null) window.clearTimeout(typeAheadTimer.current);
  }, []);

  useEffect(() => {
    if (!open) return;
    optionRefs.current[activeIndex]?.scrollIntoView?.({ block: "nearest" });
  }, [open, activeIndex]);

  function choose(option: string) {
    onChange(option);
    setOpen(false);
    triggerRef.current?.focus();
  }

  return (
    <Popover
      open={open}
      onOpenChange={(nextOpen) => {
        if (isDisabled) return;
        if (nextOpen) setActiveIndex(selectedIndex);
        setOpen(nextOpen);
      }}
    >
      <div
        className={cn("inline-select relative min-w-[136px]", open && "is-open", className)}
        onKeyDown={(event) => {
          if (isDisabled) return;
          if (event.key === "Tab") {
            setOpen(false);
            return;
          }
          if (event.key === "Escape") {
            setOpen(false);
            triggerRef.current?.focus();
            return;
          }
          if (["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) {
            event.preventDefault();
            const next =
              event.key === "Home"
                ? 0
                : event.key === "End"
                  ? options.length - 1
                  : !open
                    ? selectedIndex
                    : (activeIndex + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length;
            setActiveIndex(next);
            setOpen(true);
            triggerRef.current?.focus();
          } else if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            if (open) choose(options[activeIndex] ?? options[selectedIndex]);
            else {
              setActiveIndex(selectedIndex);
              setOpen(true);
            }
          } else if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
            typeAheadBuffer.current += event.key.toLowerCase();
            if (typeAheadTimer.current !== null) window.clearTimeout(typeAheadTimer.current);
            typeAheadTimer.current = window.setTimeout(() => {
              typeAheadBuffer.current = "";
            }, 600);
            const matchIndex = options.findIndex((opt) =>
              opt.toLowerCase().includes(typeAheadBuffer.current),
            );
            if (matchIndex >= 0) {
              setActiveIndex(matchIndex);
              if (!open) onChange(options[matchIndex]);
            }
          }
        }}
      >
        <PopoverTrigger asChild>
          <button
            ref={triggerRef}
            className={cn(
              "inline-select-trigger flex h-[34px] w-full items-center justify-between gap-2 rounded-lg border border-input bg-card px-3 text-[13px] font-normal text-foreground shadow-[var(--shadow-control)] transition-[color,background-color,border-color,box-shadow,transform] duration-150 ease-[var(--ease-tactile)] hover:border-border-strong hover:shadow-[var(--shadow-control-hover)] active:scale-[0.985] focus-visible:border-foreground/40 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/24 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-50 disabled:shadow-none disabled:active:scale-100",
              open && "border-foreground/40 ring-[3px] ring-ring/20",
            )}
            type="button"
            role="combobox"
            aria-label={ariaLabel}
            aria-haspopup="listbox"
            aria-expanded={open}
            aria-controls={open ? listId : undefined}
            aria-activedescendant={open ? `${listId}-${activeIndex}` : undefined}
            disabled={isDisabled}
          >
            <span className="truncate">{value}</span>
            <ChevronDown
              className={cn(
                "size-3.5 shrink-0 text-muted-foreground transition-transform duration-150 ease-[var(--ease-spring)]",
                open && "rotate-180 text-foreground",
              )}
              strokeWidth={1.5}
              aria-hidden="true"
            />
          </button>
        </PopoverTrigger>
        <PopoverContent
          id={listId}
          portal={portal}
          align="start"
          sideOffset={5}
          onOpenAutoFocus={(event) => event.preventDefault()}
          onCloseAutoFocus={(event) => event.preventDefault()}
          className="inline-select-menu grid max-h-[220px] min-w-[var(--radix-popover-trigger-width)] gap-0.5 overflow-y-auto p-1.5"
          role="listbox"
          aria-label={ariaLabel}
        >
          {options.map((option, index) => (
            <button
              ref={(element) => { optionRefs.current[index] = element; }}
              id={`${listId}-${index}`}
              tabIndex={-1}
              className={cn(
                "inline-select-option flex min-h-[32px] w-full items-center justify-between gap-2 rounded-[7px] px-2.5 py-1 text-left text-[13px] text-popover-foreground transition-colors duration-100 hover:bg-accent focus-visible:outline-none",
                option === value && "is-selected bg-primary-soft font-medium text-foreground",
                index === activeIndex && option !== value && "is-active bg-accent text-foreground",
              )}
              type="button"
              role="option"
              aria-selected={option === value}
              key={option}
              onMouseEnter={() => setActiveIndex(index)}
              onClick={() => choose(option)}
            >
              <span className="truncate">{option}</span>
              {showCheck && option === value && (
                <span className="inline-select-check text-foreground" aria-hidden="true">
                  <Check className="size-3.5" strokeWidth={2} />
                </span>
              )}
            </button>
          ))}
        </PopoverContent>
      </div>
    </Popover>
  );
}

export function SegmentedControl({
  value,
  options,
  onChange,
  ariaLabel,
}: {
  value: string;
  options: { value: string; label: string; icon?: ThemeMode }[];
  onChange: (value: string) => void;
  ariaLabel: string;
}) {
  const containerRef = useRef<HTMLDivElement>(null);
  const buttonRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const [indicator, setIndicator] = useState<{ left: number; width: number; ready: boolean } | null>(null);
  const hasAnimatedRef = useRef(false);
  const selectedIndex = Math.max(0, options.findIndex((option) => option.value === value));

  useLayoutEffect(() => {
    const updateIndicator = () => {
      const container = containerRef.current;
      const activeButton = buttonRefs.current[selectedIndex];
      if (!container || !activeButton) return;
      const width = activeButton.offsetWidth;
      if (width <= 0) return;
      setIndicator({
        left: activeButton.offsetLeft,
        width,
        ready: hasAnimatedRef.current,
      });
      hasAnimatedRef.current = true;
    };
    updateIndicator();
    if (typeof ResizeObserver === "undefined" || !containerRef.current) return;
    const observer = new ResizeObserver(updateIndicator);
    observer.observe(containerRef.current);
    return () => observer.disconnect();
  }, [selectedIndex, options.length]);

  function selectByIndex(index: number) {
    const clamped = (index + options.length) % options.length;
    const target = options[clamped];
    if (!target) return;
    onChange(target.value);
    buttonRefs.current[clamped]?.focus();
  }

  return (
    <div
      ref={containerRef}
      className="segmented-control relative inline-flex max-w-full flex-wrap items-center gap-0.5 rounded-[10px] bg-muted/95 p-[3px] shadow-[var(--shadow-input-inset)] ring-1 ring-inset ring-border/80"
      role="radiogroup"
      aria-label={ariaLabel}
      onKeyDown={(event) => {
        if (event.key === "ArrowRight" || event.key === "ArrowDown") {
          event.preventDefault();
          selectByIndex(selectedIndex + 1);
        } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
          event.preventDefault();
          selectByIndex(selectedIndex - 1);
        } else if (event.key === "Home") {
          event.preventDefault();
          selectByIndex(0);
        } else if (event.key === "End") {
          event.preventDefault();
          selectByIndex(options.length - 1);
        }
      }}
    >
      {indicator && (
        <span
          aria-hidden="true"
          className={cn(
            "segmented-control-indicator pointer-events-none absolute left-0 top-[3px] bottom-[3px] rounded-[7px] bg-card shadow-[var(--shadow-control)] ring-1 ring-border/75",
            indicator.ready && "transition-[transform,width] duration-200 ease-[var(--ease-spring)]",
          )}
          style={{
            width: `${indicator.width}px`,
            transform: `translate3d(${indicator.left}px, 0, 0)`,
          }}
        />
      )}
      {options.map((option, index) => {
        const selected = value === option.value;
        return (
          <button
            ref={(element) => { buttonRefs.current[index] = element; }}
            type="button"
            role="radio"
            aria-checked={selected}
            tabIndex={selected ? 0 : -1}
            className={cn(
              "relative z-10 inline-flex h-[28px] items-center gap-1.5 rounded-[7px] px-3 text-xs font-medium transition-[color,opacity,transform] duration-150 active:scale-[0.97] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35",
              selected
                ? cn(
                    "is-selected text-foreground",
                    !indicator && "bg-card shadow-[var(--shadow-control)] ring-1 ring-border/75",
                  )
                : "text-muted-foreground hover:text-foreground",
            )}
            key={option.value}
            onClick={() => onChange(option.value)}
          >
            {option.icon && <ThemeModeIcon mode={option.icon} />}
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

function ThemeModeIcon({ mode }: { mode: ThemeMode }) {
  if (mode === "light") return <Sun className="theme-mode-icon size-3.5" strokeWidth={1.5} aria-hidden="true" />;
  if (mode === "dark") return <Moon className="theme-mode-icon size-3.5" strokeWidth={1.5} aria-hidden="true" />;
  return <Monitor className="theme-mode-icon size-3.5" strokeWidth={1.5} aria-hidden="true" />;
}

// Stays inside the native store's accepted range (12–20 in
// src-tauri/src/config.rs) so the UI can never submit a value the backend rejects.
export function FontSizeStepper({
  value,
  limits,
  onChange,
  ariaLabel,
}: {
  value: number;
  limits: { min: number; max: number };
  onChange: (size: number) => void;
  ariaLabel: string;
}) {
  const size = clampFontSize(value, limits);
  const ratio = limits.max > limits.min ? (size - limits.min) / (limits.max - limits.min) : 0;

  function applySize(next: number) {
    const clamped = clampFontSize(next, limits);
    if (clamped !== size) onChange(clamped);
  }

  function handleKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    const keyTargets: Record<string, number> = {
      ArrowUp: size + 1,
      ArrowRight: size + 1,
      ArrowDown: size - 1,
      ArrowLeft: size - 1,
      PageUp: size + 2,
      PageDown: size - 2,
      Home: limits.min,
      End: limits.max,
    };
    if (keyTargets[event.key] === undefined) return;
    event.preventDefault();
    applySize(keyTargets[event.key]);
  }

  return (
    <div
      className="font-size-stepper inline-flex h-[34px] shrink-0 items-center gap-0.5 rounded-[9px] border border-input bg-card p-0.5 shadow-[var(--shadow-control)] transition-[color,background-color,border-color,box-shadow] duration-150 hover:border-border-strong hover:shadow-[var(--shadow-control-hover)] focus-visible:border-foreground/40 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/24"
      role="spinbutton"
      aria-label={ariaLabel}
      aria-valuemin={limits.min}
      aria-valuemax={limits.max}
      aria-valuenow={size}
      aria-valuetext={`${size} 像素`}
      aria-disabled={false}
      tabIndex={0}
      onKeyDown={handleKeyDown}
    >
      <button
        type="button"
        tabIndex={-1}
        aria-label={`减小${ariaLabel}`}
        title={`减小${ariaLabel}`}
        disabled={size <= limits.min}
        onClick={() => applySize(size - 1)}
        className="inline-grid size-[28px] shrink-0 place-items-center rounded-[7px] text-muted-foreground transition-[color,background-color,transform] duration-120 hover:bg-accent hover:text-foreground active:scale-90 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent disabled:active:scale-100"
      >
        <Minus className="size-3.5" strokeWidth={1.75} aria-hidden="true" />
      </button>
      <span
        className="font-size-stepper-value relative flex h-full min-w-[50px] items-center justify-center px-1.5 text-center text-[13px] font-medium tabular-nums text-foreground select-none"
        aria-hidden="true"
      >
        {size}
        <small className="ml-0.5 text-[11px] font-normal text-muted-foreground">px</small>
        <span className="pointer-events-none absolute inset-x-2 bottom-[2px] h-[2px] overflow-hidden rounded-full bg-border">
          <span
            className="block h-full w-full origin-left rounded-full bg-brand-accent/80 transition-transform duration-150 ease-[var(--ease-spring)]"
            style={{ transform: `scaleX(${Math.max(0.08, ratio)})` }}
          />
        </span>
      </span>
      <button
        type="button"
        tabIndex={-1}
        aria-label={`增大${ariaLabel}`}
        title={`增大${ariaLabel}`}
        disabled={size >= limits.max}
        onClick={() => applySize(size + 1)}
        className="inline-grid size-[28px] shrink-0 place-items-center rounded-[7px] text-muted-foreground transition-[color,background-color,transform] duration-120 hover:bg-accent hover:text-foreground active:scale-90 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent disabled:active:scale-100"
      >
        <Plus className="size-3.5" strokeWidth={1.75} aria-hidden="true" />
      </button>
    </div>
  );
}

// Translate native validation failures into an actionable save/rollback notice.
export function preferenceNoticeMessage(error: string) {
  return error.includes("must be") ? "设置未保存，已恢复之前的值，请重试。" : error;
}

export function Icon({ name }: { name: "menu" | "close" | "chevron" | "pin" | "minimize" | "maximize" | "restore" }) {
  const cls = cn("ui-icon size-[15px]", `ui-icon-${name}`);
  if (name === "menu") return <Menu className={cls} strokeWidth={1.5} aria-hidden="true" />;
  if (name === "close") return <X className={cls} strokeWidth={1.5} aria-hidden="true" />;
  if (name === "chevron") return <ChevronDown className={cls} strokeWidth={1.5} aria-hidden="true" />;
  if (name === "pin") return <Pin className={cls} strokeWidth={1.5} aria-hidden="true" />;
  if (name === "maximize") return <Maximize2 className="ui-icon ui-icon-maximize size-[13.5px]" strokeWidth={1.5} aria-hidden="true" />;
  if (name === "restore") return <Minimize2 className="ui-icon ui-icon-restore size-[13.5px]" strokeWidth={1.5} aria-hidden="true" />;
  return <Minus className={cls} strokeWidth={1.5} aria-hidden="true" />;
}

export function ProviderSetupNotice({ onOpenError }: { onOpenError: (message: string) => void }) {
  const openSettings = () => {
    void nativeInvoke("open_settings_window").catch((error) => onOpenError(String(error)));
  };

  return (
    <div
      className="provider-setup-notice flex items-center gap-3 rounded-xl border border-border bg-surface-subtle px-3.5 py-2.5 text-foreground shadow-[var(--shadow-card)]"
      role="status"
    >
      <span
        className="provider-setup-notice-icon inline-grid size-7 shrink-0 place-items-center rounded-lg border border-border bg-card text-muted-foreground shadow-[var(--shadow-control)]"
        aria-hidden="true"
      >
        <AlertCircle className="size-3.5" strokeWidth={1.6} />
      </span>
      <span className="provider-setup-notice-copy min-w-0 flex-1 grid gap-0.5">
        <strong className="text-[12.5px] font-medium leading-tight text-foreground">需要配置翻译供应商</strong>
        <span className="text-[11.5px] text-muted-foreground">添加并启用供应商后即可开始翻译</span>
      </span>
      <Button size="sm" onClick={openSettings} className="shrink-0">
        前往设置
        <ArrowRight className="size-3" strokeWidth={1.6} aria-hidden="true" />
      </Button>
    </div>
  );
}

// Insert invisible <wbr /> break hints inside long technical tokens (domains, URLs,
// paths, identifiers) so narrow columns avoid wide ragged gaps while keeping
// clipboard copy and DOM textContent byte-for-byte identical.
const LONG_BREAKABLE_TOKEN_PATTERN = /[A-Za-z0-9/](?:[A-Za-z0-9._/:?&=#~@+-]{10,})[A-Za-z0-9]/g;
const TOKEN_BREAK_DELIMITER_PATTERN = /(:\/\/|[./_?&=#:-])/g;
const IS_TOKEN_BREAK_DELIMITER = /^(?::\/\/|[./_?&=#:-])$/;

function renderReadableParagraph(paragraph: string): ReactNode {
  if (paragraph.length < 12) return paragraph;
  const nodes: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  LONG_BREAKABLE_TOKEN_PATTERN.lastIndex = 0;

  while ((match = LONG_BREAKABLE_TOKEN_PATTERN.exec(paragraph)) !== null) {
    const token = match[0];
    const start = match.index;
    if (!/[./_?&=#:-]/.test(token)) continue;

    if (start > lastIndex) nodes.push(paragraph.slice(lastIndex, start));

    const parts = token.split(TOKEN_BREAK_DELIMITER_PATTERN).filter(Boolean);
    let consumed = 0;
    for (let i = 0; i < parts.length; i += 1) {
      const part = parts[i];
      consumed += part.length;
      const remaining = token.length - consumed;
      nodes.push(part);
      if (
        i < parts.length - 1 &&
        IS_TOKEN_BREAK_DELIMITER.test(part) &&
        consumed >= 3 &&
        remaining >= 2
      ) {
        nodes.push(<wbr key={`${start}-${i}`} />);
      }
    }
    lastIndex = start + token.length;
  }

  if (lastIndex === 0) return paragraph;
  if (lastIndex < paragraph.length) nodes.push(paragraph.slice(lastIndex));
  return nodes;
}

export function ExpandableText({
  text,
  kind,
  textClassName = "",
  contentClassName = "",
  fontSize,
  lang,
  streaming = false,
  resetKey,
  withDivider = false,
  onToggleExpand,
}: {
  text: string;
  kind: "source" | "translation";
  textClassName?: string;
  contentClassName?: string;
  fontSize?: number;
  lang?: "zh-CN" | "en-US";
  streaming?: boolean;
  resetKey?: string | number;
  withDivider?: boolean;
  onToggleExpand?: (expanded: boolean) => void;
}) {
  const viewportRef = useRef<HTMLDivElement>(null);
  const textRef = useRef<HTMLDivElement>(null);
  const measurementRef = useRef<HTMLDivElement>(null);
  const animationFrameRef = useRef<number | null>(null);
  const animationTimerRef = useRef<number | null>(null);
  const animationListenerCleanupRef = useRef<(() => void) | null>(null);
  const collapsedSnapshotRef = useRef<{ height: number; width: number; fontSize?: number } | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [overflowing, setOverflowing] = useState(false);
  const [motionPhase, setMotionPhase] = useState<"idle" | "expanding" | "collapsing">("idle");
  const maxLines = kind === "source" ? 3 : 10;
  const resolvedLang = lang ?? (containsCjk(text) ? "zh-CN" : "en-US");
  const paragraphs = text
    .split(/\r\n?|\n/)
    .filter((paragraph) => paragraph.trim().length > 0);
  const renderParagraphs = (showCaret: boolean) =>
    paragraphs.map((paragraph, index) => (
      <p className="text-paragraph" key={index}>
        {renderReadableParagraph(paragraph)}
        {showCaret && index === paragraphs.length - 1 && (
          <span className="streaming-caret" aria-hidden="true" />
        )}
      </p>
    ));

  const clearViewportAnimation = () => {
    animationListenerCleanupRef.current?.();
    animationListenerCleanupRef.current = null;
    if (animationFrameRef.current !== null) {
      window.cancelAnimationFrame(animationFrameRef.current);
      animationFrameRef.current = null;
    }
    if (animationTimerRef.current !== null) {
      window.clearTimeout(animationTimerRef.current);
      animationTimerRef.current = null;
    }
    const viewport = viewportRef.current;
    if (viewport) {
      viewport.style.height = "";
      viewport.style.overflow = "";
      viewport.style.transition = "";
    }
  };

  useEffect(() => () => clearViewportAnimation(), []);

  const collapseResetKey = resetKey ?? text;
  useEffect(() => {
    clearViewportAnimation();
    collapsedSnapshotRef.current = null;
    setMotionPhase("idle");
    setExpanded(false);
    setOverflowing(false);
  }, [collapseResetKey]);

  useLayoutEffect(() => {
    if (motionPhase !== "idle") return;
    const element = textRef.current;
    const measurement = measurementRef.current;
    if (!element || !measurement) return;
    const measure = () => {
      const elementRect = element.getBoundingClientRect();
      const expandedHeight = measurement.getBoundingClientRect().height;
      if (!expanded) {
        const collapsedHeight = elementRect.height;
        const isOverflow = expandedHeight > collapsedHeight + 1;
        setOverflowing(isOverflow);
        if (isOverflow && collapsedHeight > 0) {
          collapsedSnapshotRef.current = { height: collapsedHeight, width: elementRect.width, fontSize };
        }
        return;
      }
      // If user widens the window or shrinks font size while expanded so the text
      // comfortably fits within the clamped line budget, clear the redundant collapse seam.
      const computedLineHeight = parseFloat(window.getComputedStyle(element).lineHeight);
      if (Number.isFinite(computedLineHeight) && computedLineHeight > 8 && expandedHeight > 0) {
        if (expandedHeight <= computedLineHeight * (maxLines + 0.15)) {
          setExpanded(false);
          setOverflowing(false);
        }
      }
    };
    const frame = window.requestAnimationFrame(measure);
    const resizeObserver = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    resizeObserver?.observe(element);
    resizeObserver?.observe(measurement);
    window.addEventListener("resize", measure);
    document.fonts?.addEventListener("loadingdone", measure);
    window.addEventListener("translation-fonts-changed", measure);
    return () => {
      window.cancelAnimationFrame(frame);
      resizeObserver?.disconnect();
      window.removeEventListener("resize", measure);
      document.fonts?.removeEventListener("loadingdone", measure);
      window.removeEventListener("translation-fonts-changed", measure);
    };
  }, [expanded, motionPhase, text, fontSize, maxLines]);

  const animateViewport = (fromHeight: number, toHeight: number, phase: "expanding" | "collapsing") => {
    const viewport = viewportRef.current;
    const reduceMotion =
      typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!viewport || reduceMotion || fromHeight <= 0 || toHeight <= 0 || Math.abs(toHeight - fromHeight) <= 1) {
      clearViewportAnimation();
      setMotionPhase("idle");
      return;
    }
    clearViewportAnimation();
    setMotionPhase(phase);
    viewport.style.height = `${fromHeight}px`;
    viewport.style.overflow = "hidden";
    viewport.style.transition =
      phase === "expanding"
        ? "height 220ms var(--ease-spring)"
        : "height 200ms var(--ease-tactile)";
    const finish = () => {
      clearViewportAnimation();
      setMotionPhase("idle");
    };
    const onTransitionEnd = (event: TransitionEvent) => {
      if (event.target === viewport && event.propertyName === "height") finish();
    };
    viewport.addEventListener("transitionend", onTransitionEnd);
    animationListenerCleanupRef.current = () => {
      viewport.removeEventListener("transitionend", onTransitionEnd);
    };
    animationFrameRef.current = window.requestAnimationFrame(() => {
      animationFrameRef.current = null;
      viewport.style.height = `${toHeight}px`;
    });
    animationTimerRef.current = window.setTimeout(finish, 260);
  };

  const toggleExpanded = () => {
    const element = textRef.current;
    const measurement = measurementRef.current;
    if (!expanded) {
      const currentRect = element?.getBoundingClientRect();
      const fromHeight = currentRect?.height ?? 0;
      const toHeight = measurement?.getBoundingClientRect().height ?? 0;
      if (currentRect && fromHeight > 0) {
        collapsedSnapshotRef.current = { height: fromHeight, width: currentRect.width, fontSize };
      }
      setExpanded(true);
      onToggleExpand?.(true);
      animateViewport(fromHeight, toHeight, "expanding");
      return;
    }
    const currentRect = element?.getBoundingClientRect();
    const fromHeight = currentRect?.height ?? 0;
    const saved = collapsedSnapshotRef.current;
    const canAnimateCollapse =
      Boolean(saved) &&
      Boolean(currentRect) &&
      Math.abs((currentRect?.width ?? 0) - (saved?.width ?? 0)) < 1 &&
      saved?.fontSize === fontSize;
    setExpanded(false);
    onToggleExpand?.(false);
    if (canAnimateCollapse && saved) {
      animateViewport(fromHeight, saved.height, "collapsing");
    } else {
      clearViewportAnimation();
      setMotionPhase("idle");
    }
  };

  const isClamped = !expanded && motionPhase !== "collapsing";
  const canExpand = overflowing;
  const textLabel = kind === "source" ? "原文" : "译文";
  const fontStyle = fontSize ? { fontSize: `${fontSize}px` } : undefined;
  const isSource = kind === "source";

  return (
    <div
      className={cn(
        "text-expandable",
        `${kind}-expandable`,
        isClamped && "is-clamped",
        expanded && "is-expanded",
        overflowing && "is-overflowing",
      )}
    >
      <div
        className={cn(
          "text-content-frame",
          contentClassName,
          withDivider && (canExpand ? "pb-2" : "pb-3"),
        )}
      >
        <div ref={viewportRef} className="text-viewport">
          <div
            ref={textRef}
            lang={resolvedLang}
            className={cn(
              "text-content select-text text-foreground",
              kind,
              textClassName,
            )}
            style={fontStyle}
          >
            {renderParagraphs(streaming)}
          </div>
          <div
            ref={measurementRef}
            lang={resolvedLang}
            className={cn("text-content text-measure", kind, textClassName)}
            style={fontStyle}
            aria-hidden="true"
          >
            {renderParagraphs(false)}
          </div>
        </div>
      </div>
      {withDivider ? (
        canExpand ? (
          <div
            className="translation-divider source-expand-seam group/seam flex items-center"
            data-state={expanded ? "expanded" : "collapsed"}
          >
            <span
              className="h-px flex-1 bg-border-strong/75 transition-colors duration-150 group-hover/seam:bg-border-strong"
              aria-hidden="true"
            />
            <button
              type="button"
              className={cn(
                "text-expand-button group/btn inline-grid h-[18px] w-8 shrink-0 place-items-center rounded-full border border-border-strong/65 bg-card text-foreground/58 shadow-[var(--shadow-card)] transition-[color,background-color,border-color,box-shadow,transform] duration-150 ease-[var(--ease-tactile)] hover:border-border-strong hover:text-foreground hover:shadow-[var(--shadow-control)] active:scale-[0.94] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35",
                `${kind}-expand-button`,
              )}
              aria-label={expanded ? `收起完整${textLabel}` : `展开完整${textLabel}`}
              aria-expanded={expanded}
              onClick={toggleExpanded}
            >
              <ChevronDown
                className={cn(
                  "size-3 transition-transform duration-200 ease-[var(--ease-spring)]",
                  expanded ? "rotate-180 group-hover/btn:-translate-y-[0.5px]" : "group-hover/btn:translate-y-[0.5px]",
                )}
                strokeWidth={1.75}
                aria-hidden="true"
              />
            </button>
            <span
              className="h-px flex-1 bg-border-strong/75 transition-colors duration-150 group-hover/seam:bg-border-strong"
              aria-hidden="true"
            />
          </div>
        ) : (
          <div className="translation-divider h-px bg-border-strong/75" aria-hidden="true" />
        )
      ) : (
        canExpand && (
          <div
            className={cn(
              "text-expand-seam group/seam mt-2 flex items-center",
              `${kind}-expand-seam`,
            )}
            data-state={expanded ? "expanded" : "collapsed"}
          >
            <span
              className={cn(
                "h-px flex-1 transition-colors duration-150",
                isSource
                  ? "bg-border-strong/70 group-hover/seam:bg-border-strong"
                  : "bg-border group-hover/seam:bg-border-strong/75",
              )}
              aria-hidden="true"
            />
            <button
              type="button"
              className={cn(
                "text-expand-button group/btn inline-grid h-[18px] w-8 shrink-0 place-items-center rounded-full border text-foreground/58 transition-[color,background-color,border-color,box-shadow,transform] duration-150 ease-[var(--ease-tactile)] hover:border-border-strong hover:bg-card hover:text-foreground hover:shadow-[var(--shadow-control)] active:scale-[0.94] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35",
                isSource
                  ? "border-border-strong/65 bg-card shadow-[var(--shadow-card)]"
                  : "border-border-strong/55 bg-surface-subtle",
                `${kind}-expand-button`,
              )}
              aria-label={expanded ? `收起完整${textLabel}` : `展开完整${textLabel}`}
              aria-expanded={expanded}
              onClick={toggleExpanded}
            >
              <ChevronDown
                className={cn(
                  "size-3 transition-transform duration-200 ease-[var(--ease-spring)]",
                  expanded ? "rotate-180 group-hover/btn:-translate-y-[0.5px]" : "group-hover/btn:translate-y-[0.5px]",
                )}
                strokeWidth={1.75}
                aria-hidden="true"
              />
            </button>
            <span
              className={cn(
                "h-px flex-1 transition-colors duration-150",
                isSource
                  ? "bg-border-strong/70 group-hover/seam:bg-border-strong"
                  : "bg-border group-hover/seam:bg-border-strong/75",
              )}
              aria-hidden="true"
            />
          </div>
        )
      )}
    </div>
  );
}

export function QuickTranslateIcon() {
  return <Sparkles className="quick-translate-icon size-[15px]" strokeWidth={1.5} aria-hidden="true" />;
}

export function ReturnToFloatIcon() {
  return <ArrowLeftFromLine className="quick-translate-icon size-[15px]" strokeWidth={1.5} aria-hidden="true" />;
}

export function SearchIcon({ className = "provider-search-icon" }: { className?: string }) {
  return <Search className={cn("size-3.5 shrink-0 text-muted-foreground", className)} strokeWidth={1.5} aria-hidden="true" />;
}

export function ModelAddIcon() {
  return <Plus className="model-toolbar-icon size-3.5" strokeWidth={1.5} aria-hidden="true" />;
}

export function ModelRefreshIcon() {
  return <RotateCw className="model-toolbar-icon model-refresh-icon size-3.5" strokeWidth={1.5} aria-hidden="true" />;
}

export function DeleteIcon() {
  return <Trash2 className="provider-context-menu-icon size-3.5" strokeWidth={1.5} aria-hidden="true" />;
}

export function AvailableModelsDialog({
  provider,
  models,
  selectedModels,
  isLoading,
  fetchError,
  closeButtonRef,
  restoreFocusRef,
  onToggle,
  onClose,
  onRetry,
}: {
  provider: SettingsProvider;
  models: string[];
  selectedModels: string[];
  isLoading: boolean;
  fetchError: string;
  closeButtonRef: React.RefObject<HTMLButtonElement | null>;
  restoreFocusRef: React.RefObject<HTMLButtonElement | null>;
  onToggle: (model: string) => void;
  onClose: () => void;
  onRetry: () => void;
}) {
  const [search, setSearch] = useState("");
  const searchInputRef = useRef<HTMLInputElement>(null);
  const normalizedSearch = search.trim().toLowerCase();
  const visibleModels = normalizedSearch
    ? models.filter((model) => model.toLowerCase().includes(normalizedSearch))
    : models;
  const selectedCount = models.filter((model) => selectedModels.includes(model)).length;

  useDialogLifecycle(true, onClose, closeButtonRef, restoreFocusRef);

  return (
    <Dialog open modal={false} onOpenChange={(nextOpen) => { if (!nextOpen) onClose(); }}>
      <DialogContent
        className="model-dialog-card max-w-[min(540px,calc(100vw-32px))]"
        aria-label={`${provider.vendor} 可用模型`}
        backdropLabel="关闭可用模型窗口"
        onBackdropClick={onClose}
        onEscapeKeyDown={(event) => {
          if (search) {
            event.preventDefault();
            setSearch("");
          }
        }}
      >
        <DialogHeader>
          <div className="model-dialog-heading flex items-center gap-2">
            <ProviderIcon provider={provider} size="xs" />
            <DialogTitle asChild>
              <h2>{provider.vendor}模型</h2>
            </DialogTitle>
          </div>
          <Button
            ref={closeButtonRef}
            variant="ghost"
            size="icon"
            className="model-dialog-close"
            onClick={onClose}
            aria-label="关闭可用模型"
            title="关闭"
          >
            <Icon name="close" />
          </Button>
        </DialogHeader>

        {isLoading ? (
          <div
            className="model-dialog-loading flex flex-col items-center justify-center gap-2 px-6 py-10 text-center"
            role="status"
            aria-live="polite"
            aria-label={`正在获取 ${provider.vendor} 模型`}
          >
            <Loader2 className="size-5 animate-spin text-muted-foreground" strokeWidth={1.5} aria-hidden="true" />
            <strong className="text-[13px] font-medium text-foreground">正在获取模型</strong>
            <p className="text-xs text-muted-foreground">正在连接 {provider.vendor}，请稍候…</p>
          </div>
        ) : fetchError ? (
          <div
            className="model-dialog-empty model-dialog-error flex flex-col items-center justify-center gap-2 px-6 py-9 text-center"
            role="alert"
          >
            <span className="inline-grid size-8 place-items-center rounded-full bg-destructive/10 text-destructive" aria-hidden="true">
              <CircleAlert className="size-4" strokeWidth={1.5} />
            </span>
            <strong className="text-[13px] font-medium text-foreground">获取模型失败</strong>
            <p className="max-w-[340px] text-xs leading-relaxed text-muted-foreground">{fetchError}</p>
            <Button variant="outline" size="sm" onClick={onRetry} className="mt-1">
              重新获取
            </Button>
          </div>
        ) : models.length > 0 ? (
          <>
            <div className="border-b border-border/75 bg-surface-subtle/50 px-3.5 py-2.5">
              <div className="relative flex items-center">
                <SearchIcon className="pointer-events-none absolute left-2.5 size-3.5 text-muted-foreground/80" />
                <Input
                  ref={searchInputRef}
                  autoComplete="off"
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Escape" && search) {
                      event.preventDefault();
                      event.stopPropagation();
                      setSearch("");
                    }
                  }}
                  placeholder="搜索模型名称…"
                  aria-label="搜索可用模型"
                  className={cn("h-8 rounded-lg bg-card pl-8 text-xs shadow-none", search && "pr-8")}
                />
                {search && (
                  <button
                    type="button"
                    onClick={() => {
                      setSearch("");
                      searchInputRef.current?.focus();
                    }}
                    aria-label="清空模型搜索"
                    className="absolute right-1.5 inline-grid size-5 place-items-center rounded-[5px] text-muted-foreground hover:bg-accent hover:text-foreground"
                  >
                    <X className="size-3" strokeWidth={1.75} aria-hidden="true" />
                  </button>
                )}
              </div>
            </div>
            {visibleModels.length > 0 ? (
              <div
                className="model-dialog-list grid max-h-[min(460px,calc(82vh-176px))] gap-1.5 overflow-y-auto p-3.5"
                role="list"
                aria-label={`${provider.vendor} 可用模型列表`}
              >
                {visibleModels.map((model) => {
                  const added = selectedModels.includes(model);
                  return (
                    <div
                      className={cn(
                        "model-dialog-option flex items-center gap-2.5 rounded-lg border px-3 py-2 transition-[color,background-color,border-color] duration-120",
                        added
                          ? "border-border-strong/70 bg-primary-soft/55"
                          : "border-border bg-card hover:border-border-strong/70 hover:bg-accent/55",
                      )}
                      role="listitem"
                      key={model}
                    >
                      <ProviderIcon provider={provider} size="xs" />
                      <strong className="min-w-0 flex-1 truncate text-[13px] font-normal text-foreground">
                        {model}
                      </strong>
                      <Button
                        variant={added ? "secondary" : "outline"}
                        size="icon-sm"
                        className={cn(
                          "model-dialog-action",
                          added && "is-remove hover:border-destructive/30 hover:bg-destructive/10 hover:text-destructive",
                        )}
                        onClick={() => onToggle(model)}
                        aria-label={added ? `移除模型 ${model}` : `添加模型 ${model}`}
                        title={added ? "移除模型" : "添加模型"}
                      >
                        {added ? <Minus className="size-3.5" strokeWidth={1.6} /> : <Plus className="size-3.5" strokeWidth={1.6} />}
                      </Button>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="px-6 py-10 text-center text-xs text-muted-foreground">
                未找到包含「{search.trim()}」的模型
              </div>
            )}
          </>
        ) : (
          <div className="model-dialog-empty flex flex-col items-center justify-center gap-2 px-6 py-10 text-center">
            <span className="inline-grid size-8 place-items-center rounded-full bg-muted text-muted-foreground" aria-hidden="true">
              <ModelRefreshIcon />
            </span>
            <strong className="text-[13px] font-medium text-foreground">没有获取到可用模型</strong>
            <p className="text-xs text-muted-foreground">请检查接口地址或稍后重新获取。</p>
          </div>
        )}

        <DialogFooter className="justify-between">
          <span className="text-xs tabular-nums text-muted-foreground">
            {!isLoading && !fetchError && models.length > 0 ? `已选 ${selectedCount} 项` : ""}
          </span>
          <Button size="sm" onClick={onClose}>
            {isLoading ? "隐藏" : "完成"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function SettingsNavIcon({ name }: { name: "preferences" | "providers" | "shortcuts" | "proxy" | "about" }) {
  const cls = "settings-nav-icon size-[15px] shrink-0";
  if (name === "preferences") return <SlidersHorizontal className={cls} strokeWidth={1.5} aria-hidden="true" />;
  if (name === "providers") return <Cpu className={cls} strokeWidth={1.5} aria-hidden="true" />;
  if (name === "shortcuts") return <Keyboard className={cls} strokeWidth={1.5} aria-hidden="true" />;
  if (name === "proxy") return <Network className={cls} strokeWidth={1.5} aria-hidden="true" />;
  return <Info className={cls} strokeWidth={1.5} aria-hidden="true" />;
}

export { BrandMark } from "./BrandGlyph";

export function AboutIcon({ name }: { name: "version" | "github" | "issues" }) {
  if (name === "github") {
    return (
      <svg className="about-icon about-icon-github size-[15px] fill-current" viewBox="0 0 24 24" aria-hidden="true">
        <path d={GITHUB_ICON_PATH} />
      </svg>
    );
  }
  if (name === "version") return <History className="about-icon size-[15px]" strokeWidth={1.5} aria-hidden="true" />;
  return <CircleAlert className="about-icon size-[15px]" strokeWidth={1.5} aria-hidden="true" />;
}
