import type { ProviderTranslationResult, Translation, TranslationStreamUpdate } from "./providerCatalog";
import { translationResultKey } from "./providerCatalog";

function isCompletedResult(result: ProviderTranslationResult) {
  return !result.streaming && Boolean(result.translation || result.error);
}

// Event delivery and IPC replies can arrive out of order within the same batch.
// Revisions distinguish independent model retries within the same batch, while
// streamSeq orders incremental streaming updates within a single revision.
export function mergeTranslationSnapshot(current: Translation | null, incoming: Translation): Translation {
  if (!current || current.requestId !== incoming.requestId) return incoming;
  const previous = new Map(current.results.map((result) => [translationResultKey(result), result]));
  const results = incoming.results.map((result) => {
    const existing = previous.get(translationResultKey(result));
    if (!existing) return result;
    const previousRevision = existing.revision ?? 0;
    const incomingRevision = result.revision ?? 0;
    if (previousRevision !== incomingRevision) return previousRevision > incomingRevision ? existing : result;
    if (isCompletedResult(existing)) return existing;
    if (isCompletedResult(result)) return result;
    const previousSeq = existing.streamSeq ?? 0;
    const incomingSeq = result.streamSeq ?? 0;
    if (previousSeq !== incomingSeq) return previousSeq > incomingSeq ? existing : result;
    if (existing.translation && (!result.translation || result.translation.length < existing.translation.length)) {
      return existing;
    }
    return result;
  });
  const unchanged = current.source === incoming.source && current.targetLanguage === incoming.targetLanguage && results.length === current.results.length
    && results.every((result, index) => {
      const previous = current.results[index];
      return translationResultKey(previous) === translationResultKey(result)
        && previous.revision === result.revision && previous.targetLanguage === result.targetLanguage
        && previous.translation === result.translation && previous.error === result.error
        && Boolean(previous.streaming) === Boolean(result.streaming)
        && (previous.streamSeq ?? 0) === (result.streamSeq ?? 0);
    });
  return unchanged ? current : { ...incoming, results };
}

export function applyTranslationStreamUpdate(
  current: Translation | null,
  update: TranslationStreamUpdate,
): Translation | null {
  if (!current || current.requestId !== update.requestId) return current;
  const targetKey = translationResultKey(update);
  let changed = false;
  const results = current.results.map((existing) => {
    if (translationResultKey(existing) !== targetKey) return existing;
    if ((existing.revision ?? 0) !== update.revision) return existing;
    if (isCompletedResult(existing)) return existing;
    if (update.streamSeq <= (existing.streamSeq ?? 0)) return existing;
    changed = true;
    return {
      ...existing,
      translation: update.translation,
      error: null,
      streaming: true,
      streamSeq: update.streamSeq,
    };
  });
  return changed ? { ...current, results } : current;
}
