import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

// Pacing constants for smooth streaming reveal (weighted character units per second).
// CJK characters weigh 1.0 (~24 chars/sec ≈ 42ms/char), Latin characters weigh 0.48
// (~50 chars/sec ≈ 20ms/char), and whitespace weighs 0.25.
const BASE_UNITS_PER_SECOND = 24;
const SOFT_BACKLOG_UNITS = 24;
const BACKLOG_CATCHUP_FACTOR = 0.45;
const MAX_UNITS_PER_SECOND = 100;
const MAX_FRAME_DELTA_MS = 50;

const CJK_FULLWIDTH_RE =
  /[\u3000-\u303F\u3040-\u30FF\u3400-\u4DBF\u4E00-\u9FFF\uAC00-\uD7AF\uF900-\uFAFF\uFF00-\uFFEF]/;

function charWeight(char: string): number {
  if (/\s/.test(char)) return 0.25;
  if (CJK_FULLWIDTH_RE.test(char)) return 1;
  return 0.48;
}

function buildPrefixWeights(chars: string[]): number[] {
  const prefix = new Array<number>(chars.length + 1);
  prefix[0] = 0;
  for (let i = 0; i < chars.length; i += 1) {
    prefix[i + 1] = prefix[i] + charWeight(chars[i]);
  }
  return prefix;
}

function initialVisibleCount(chars: string[]): number {
  if (chars.length === 0) return 0;
  const firstNonWhitespace = chars.findIndex((char) => !/\s/.test(char));
  return firstNonWhitespace >= 0 ? firstNonWhitespace + 1 : chars.length;
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

interface RevealState {
  key: string;
  count: number;
  smoothed: boolean;
  hadText: boolean;
}

function deriveRevealState(
  state: RevealState,
  revealKey: string,
  targetChars: string[],
  streaming: boolean,
  reducedMotion: boolean,
): RevealState {
  if (state.key !== revealKey) {
    const smoothed = streaming && !reducedMotion;
    const hadText = targetChars.length > 0;
    const count = !hadText ? 0 : smoothed ? initialVisibleCount(targetChars) : targetChars.length;
    return { key: revealKey, count, smoothed, hadText };
  }

  const smoothed = (state.smoothed || streaming) && !reducedMotion;
  if (targetChars.length === 0) {
    return { key: revealKey, count: 0, smoothed, hadText: false };
  }
  if (!state.hadText) {
    const count = smoothed ? initialVisibleCount(targetChars) : targetChars.length;
    return { key: revealKey, count, smoothed, hadText: true };
  }
  const count = smoothed ? Math.min(state.count, targetChars.length) : targetChars.length;
  return { key: revealKey, count, smoothed, hadText: true };
}

export interface SmoothedStreamState {
  displayedText: string | null;
  isRevealing: boolean;
}

export function useSmoothedStreamText(
  targetText: string | null,
  streaming: boolean,
  revealKey: string,
): SmoothedStreamState {
  const targetChars = useMemo(() => (targetText ? Array.from(targetText) : []), [targetText]);
  const prefixWeights = useMemo(() => buildPrefixWeights(targetChars), [targetChars]);
  const reducedMotion = prefersReducedMotion();

  const [state, setState] = useState<RevealState>(() => {
    const smoothed = streaming && !reducedMotion;
    const hadText = targetChars.length > 0;
    const count = !hadText ? 0 : smoothed ? initialVisibleCount(targetChars) : targetChars.length;
    return { key: revealKey, count, smoothed, hadText };
  });

  const effectiveState = deriveRevealState(state, revealKey, targetChars, streaming, reducedMotion);
  const stateChanged =
    effectiveState.key !== state.key ||
    effectiveState.count !== state.count ||
    effectiveState.smoothed !== state.smoothed ||
    effectiveState.hadText !== state.hadText;

  if (stateChanged) {
    setState(effectiveState);
  }

  const targetCharsRef = useRef(targetChars);
  const prefixWeightsRef = useRef(prefixWeights);
  const countRef = useRef(effectiveState.count);
  const unitBudgetRef = useRef(0);
  const resetSignature = `${effectiveState.key}:${effectiveState.hadText ? "1" : "0"}`;
  const lastResetSignatureRef = useRef(resetSignature);

  useLayoutEffect(() => {
    targetCharsRef.current = targetChars;
    prefixWeightsRef.current = prefixWeights;
    countRef.current = effectiveState.count;
    if (lastResetSignatureRef.current !== resetSignature) {
      lastResetSignatureRef.current = resetSignature;
      unitBudgetRef.current = 0;
    }
  });

  const hasPendingChars = effectiveState.smoothed && effectiveState.count < targetChars.length;

  useEffect(() => {
    if (!hasPendingChars) {
      unitBudgetRef.current = 0;
      return;
    }

    let cancelled = false;
    let frameId = 0;
    let lastTime = performance.now();

    const step = () => {
      if (cancelled) return;
      const now = performance.now();
      const elapsedMs = Math.min(MAX_FRAME_DELTA_MS, Math.max(0, now - lastTime));
      lastTime = now;

      const weights = prefixWeightsRef.current;
      const totalLength = targetCharsRef.current.length;
      let nextCount = Math.min(countRef.current, totalLength);

      if (nextCount < totalLength) {
        const remainingUnits = weights[totalLength] - weights[nextCount];
        const rate = Math.min(
          MAX_UNITS_PER_SECOND,
          BASE_UNITS_PER_SECOND + Math.max(0, remainingUnits - SOFT_BACKLOG_UNITS) * BACKLOG_CATCHUP_FACTOR,
        );
        let budget = unitBudgetRef.current + (rate * elapsedMs) / 1000;

        while (nextCount < totalLength) {
          const nextWeight = weights[nextCount + 1] - weights[nextCount];
          if (budget < nextWeight) break;
          budget -= nextWeight;
          nextCount += 1;
        }

        unitBudgetRef.current = nextCount >= totalLength ? 0 : budget;
        if (nextCount !== countRef.current) {
          countRef.current = nextCount;
          setState((prev) => {
            if (prev.key !== revealKey) return prev;
            const clamped = Math.min(nextCount, targetCharsRef.current.length);
            return prev.count === clamped ? prev : { ...prev, count: clamped };
          });
        }
      }

      if (!cancelled && nextCount < targetCharsRef.current.length) {
        frameId = window.requestAnimationFrame(step);
      }
    };

    frameId = window.requestAnimationFrame(step);
    return () => {
      cancelled = true;
      window.cancelAnimationFrame(frameId);
    };
  }, [hasPendingChars, revealKey]);

  const displayedText =
    targetChars.length === 0
      ? null
      : effectiveState.count >= targetChars.length
        ? targetText
        : targetChars.slice(0, effectiveState.count).join("");

  const isRevealing = streaming || hasPendingChars;

  return { displayedText, isRevealing };
}
