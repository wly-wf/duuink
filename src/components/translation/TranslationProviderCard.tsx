import { useEffect } from "react";
import { Check, ChevronDown, Copy, Languages, Loader2 } from "lucide-react";
import { useSmoothedStreamText } from "../../hooks/useSmoothedStreamText";
import {
  type ProviderTranslationResult,
  type SettingsProvider,
  type TargetLanguage,
  translationLanguageClass,
} from "../../lib/providerCatalog";
import { ExpandableText } from "../ExpandableText";
import { ModelRefreshIcon, ProviderIcon } from "../sharedUI";
import { ActionTooltip } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

export interface TranslationProviderCardProps {
  requestId?: number;
  source: string;
  providerResult: ProviderTranslationResult;
  provider: SettingsProvider;
  resultKey: string;
  isOpen: boolean;
  targetLanguage: TargetLanguage;
  loading: boolean;
  switching: boolean;
  refreshing: boolean;
  isCopied: boolean;
  translationFontSize: number;
  onCardElement?: (element: HTMLElement | null) => void;
  onVisualStreamingChange?: (resultKey: string, streaming: boolean) => void;
  onExpandChange?: (expanded: boolean) => void;
  onToggleOpen: () => void;
  onCopy: () => void;
  onSwitchTarget: () => void;
  onRefresh: () => void;
}

export function TranslationProviderCard({
  requestId,
  source,
  providerResult,
  provider,
  resultKey,
  isOpen,
  targetLanguage,
  loading,
  switching,
  refreshing,
  isCopied,
  translationFontSize,
  onCardElement,
  onVisualStreamingChange,
  onExpandChange,
  onToggleOpen,
  onCopy,
  onSwitchTarget,
  onRefresh,
}: TranslationProviderCardProps) {
  const isStreaming = Boolean(providerResult.streaming);
  const revealKey = `${requestId ?? 0}:${providerResult.revision ?? 0}`;
  const { displayedText, isRevealing } = useSmoothedStreamText(
    providerResult.translation ?? null,
    isStreaming,
    revealKey,
  );
  const isVisuallyStreaming = isStreaming || isRevealing;
  const directionLabel = `当前译为${targetLanguage === "zh" ? "中文" : "英文"}，切换为${targetLanguage === "zh" ? "英文" : "中文"}（仅此模型）`;

  useEffect(() => {
    onVisualStreamingChange?.(resultKey, isVisuallyStreaming);
    return () => onVisualStreamingChange?.(resultKey, false);
  }, [resultKey, isVisuallyStreaming, onVisualStreamingChange]);

  return (
    <article
      ref={onCardElement}
      className={cn(
        "provider-card is-active overflow-hidden rounded-[11px] border border-border-strong/65 bg-card shadow-[var(--shadow-card)] transition-[border-color] duration-150 hover:border-border-strong",
        isOpen && "is-open",
      )}
    >
      <div
        className={cn(
          "provider-card-header flex items-center justify-between gap-1 bg-card px-3",
          isOpen ? "pb-1.5 pt-2.5" : "py-2.5",
        )}
      >
        <button
          type="button"
          className="provider-header -ml-1 flex min-w-0 flex-1 items-center gap-2 rounded-[6px] px-1 py-0.5 text-left text-foreground/78 transition-colors hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35"
          onClick={onToggleOpen}
          aria-expanded={isOpen}
        >
          <ProviderIcon provider={provider} size="xs" />
          <span className="provider-heading min-w-0 flex-1 truncate">
            <strong className="block truncate text-xs font-medium text-foreground/78">
              {provider.model}/{provider.vendor}
            </strong>
          </span>
        </button>
        {providerResult.translation && !isVisuallyStreaming && (
          <ActionTooltip label={isCopied ? "已复制" : "复制译文"}>
            <button
              className={cn(
                "provider-copy-button inline-grid size-6 shrink-0 place-items-center rounded-[6px] transition-[color,background-color,transform] duration-120 active:scale-90",
                isCopied
                  ? "bg-emerald-500/12 text-emerald-700 ring-1 ring-inset ring-emerald-500/20 dark:text-emerald-400"
                  : "text-foreground/68 hover:bg-accent hover:text-foreground",
              )}
              type="button"
              aria-label={isCopied ? "已复制译文" : `复制 ${provider.vendor} 的 ${provider.model} 译文`}
              onClick={onCopy}
            >
              {isCopied ? (
                <Check className="size-3.5" strokeWidth={1.8} aria-hidden="true" />
              ) : (
                <Copy className="size-3.5" strokeWidth={1.6} aria-hidden="true" />
              )}
            </button>
          </ActionTooltip>
        )}
        <ActionTooltip label={switching ? "正在切换翻译方向…" : directionLabel}>
          <button
            className="provider-direction-button inline-grid size-6 shrink-0 place-items-center rounded-[6px] text-foreground/68 transition-[color,background-color,transform] duration-120 hover:bg-accent hover:text-foreground active:scale-90 disabled:pointer-events-none disabled:opacity-35"
            type="button"
            aria-label={`${provider.vendor} 的 ${provider.model}：${directionLabel}`}
            aria-busy={switching}
            disabled={switching || !requestId}
            onClick={onSwitchTarget}
          >
            <Languages
              className={cn("size-3.5", switching && "animate-pulse text-foreground")}
              strokeWidth={1.6}
              aria-hidden="true"
            />
          </button>
        </ActionTooltip>
        <ActionTooltip label="重新翻译">
          <button
            className="provider-refresh-button inline-grid size-6 shrink-0 place-items-center rounded-[6px] text-foreground/68 transition-[color,background-color,transform] duration-120 hover:bg-accent hover:text-foreground active:scale-90 disabled:pointer-events-none disabled:opacity-35"
            type="button"
            onClick={onRefresh}
            disabled={isVisuallyStreaming || (!providerResult.translation && !providerResult.error) || refreshing}
            aria-label={`重新翻译 ${provider.vendor} 的 ${provider.model}`}
          >
            <span className={cn(refreshing && "animate-spin")}>
              <ModelRefreshIcon />
            </span>
          </button>
        </ActionTooltip>
        <button
          className="provider-collapse-button inline-grid size-6 shrink-0 place-items-center rounded-[6px] text-foreground/68 transition-[color,background-color,transform] duration-120 hover:bg-accent hover:text-foreground active:scale-90"
          type="button"
          onClick={onToggleOpen}
          aria-label={`${isOpen ? "收起" : "展开"} ${provider.vendor} 的 ${provider.model}`}
          aria-expanded={isOpen}
        >
          <ChevronDown
            className={cn("size-3.5 transition-transform duration-150 ease-[var(--ease-spring)]", !isOpen && "-rotate-90")}
            strokeWidth={1.6}
            aria-hidden="true"
          />
        </button>
      </div>

      {isOpen && (
        <div
          className="provider-body px-3 pb-3 pt-0.5"
          aria-busy={isVisuallyStreaming || (!providerResult.translation && !providerResult.error && loading)}
        >
          <div className="text-line translation-line">
            {displayedText ? (
              <div
                className={cn("translation-reveal", isVisuallyStreaming && "is-streaming")}
                key={revealKey}
              >
                <div className="translation-reveal-inner">
                  <ExpandableText
                    kind="translation"
                    text={displayedText}
                    textClassName={translationLanguageClass(source, targetLanguage)}
                    lang={targetLanguage === "en" ? "en-US" : "zh-CN"}
                    fontSize={translationFontSize}
                    streaming={isVisuallyStreaming}
                    resetKey={revealKey}
                    onToggleExpand={onExpandChange}
                  />
                </div>
              </div>
            ) : (
              <div
                className={cn(
                  "provider-placeholder flex items-center gap-2 text-[13px]",
                  providerResult.error ? "text-destructive" : "text-foreground/70",
                )}
                role="status"
                aria-live="polite"
              >
                {!providerResult.error && loading ? (
                  <Loader2 className="size-3.5 shrink-0 animate-spin text-foreground/68" strokeWidth={1.6} aria-hidden="true" />
                ) : (
                  <span
                    className={cn(
                      "placeholder-dot inline-block size-1.5 shrink-0 rounded-full",
                      providerResult.error ? "bg-destructive" : "bg-foreground/45",
                    )}
                    aria-hidden="true"
                  />
                )}
                <span>{providerResult.error ?? (loading ? "翻译中…" : "翻译失败")}</span>
              </div>
            )}
          </div>
        </div>
      )}
    </article>
  );
}
