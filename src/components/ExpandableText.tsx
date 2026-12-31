import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";
import { containsCjk } from "../lib/providerCatalog";
import { cn } from "@/lib/utils";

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

interface ExpandSeamProps {
  kind: "source" | "translation";
  expanded: boolean;
  withDivider: boolean;
  onToggle: () => void;
}

function ExpandSeam({ kind, expanded, withDivider, onToggle }: ExpandSeamProps) {
  const isSource = kind === "source";
  const textLabel = isSource ? "原文" : "译文";
  const lineClass = withDivider
    ? "bg-border-strong/75 group-hover/seam:bg-border-strong"
    : isSource
      ? "bg-border-strong/70 group-hover/seam:bg-border-strong"
      : "bg-border group-hover/seam:bg-border-strong/75";
  const buttonSurfaceClass =
    withDivider || isSource
      ? "border-border-strong/65 bg-card shadow-[var(--shadow-card)]"
      : "border-border-strong/55 bg-surface-subtle hover:bg-card";

  return (
    <div
      className={cn(
        "group/seam flex items-center",
        withDivider
          ? "translation-divider source-expand-seam"
          : cn("text-expand-seam mt-2", `${kind}-expand-seam`),
      )}
      data-state={expanded ? "expanded" : "collapsed"}
    >
      <span className={cn("h-px flex-1 transition-colors duration-150", lineClass)} aria-hidden="true" />
      <button
        type="button"
        className={cn(
          "text-expand-button group/btn inline-grid h-[18px] w-8 shrink-0 place-items-center rounded-full border text-foreground/58 transition-[color,background-color,border-color,box-shadow,transform] duration-150 ease-[var(--ease-tactile)] hover:border-border-strong hover:text-foreground hover:shadow-[var(--shadow-control)] active:scale-[0.94] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/35",
          buttonSurfaceClass,
          `${kind}-expand-button`,
        )}
        aria-label={expanded ? `收起完整${textLabel}` : `展开完整${textLabel}`}
        aria-expanded={expanded}
        onClick={onToggle}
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
      <span className={cn("h-px flex-1 transition-colors duration-150", lineClass)} aria-hidden="true" />
    </div>
  );
}

export interface ExpandableTextProps {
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
}: ExpandableTextProps) {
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
  const paragraphs = useMemo(
    () => text.split(/\r\n?|\n/).filter((paragraph) => paragraph.trim().length > 0),
    [text],
  );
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
  const fontStyle = fontSize ? { fontSize: `${fontSize}px` } : undefined;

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
            className={cn("text-content select-text text-foreground", kind, textClassName)}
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
          <ExpandSeam kind={kind} expanded={expanded} withDivider onToggle={toggleExpanded} />
        ) : (
          <div className="translation-divider h-px bg-border-strong/75" aria-hidden="true" />
        )
      ) : (
        canExpand && (
          <ExpandSeam kind={kind} expanded={expanded} withDivider={false} onToggle={toggleExpanded} />
        )
      )}
    </div>
  );
}
