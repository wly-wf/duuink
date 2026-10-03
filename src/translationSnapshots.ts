import type { Translation } from "./providerCatalog";
import { translationResultKey } from "./providerCatalog";

// Event delivery and IPC replies can arrive out of order within the same batch.
// Revisions distinguish independent model retries within the same batch.
export function mergeTranslationSnapshot(current: Translation | null, incoming: Translation): Translation {
  if (!current || current.requestId !== incoming.requestId) return incoming;
  const previous = new Map(current.results.map((result) => [translationResultKey(result), result]));
  const results = incoming.results.map((result) => {
    const existing = previous.get(translationResultKey(result));
    if (!existing) return result;
    const previousRevision = existing.revision ?? 0;
    const incomingRevision = result.revision ?? 0;
    if (previousRevision !== incomingRevision) return previousRevision > incomingRevision ? existing : result;
    return existing.translation || existing.error ? existing : result;
  });
  const unchanged = current.source === incoming.source && current.targetLanguage === incoming.targetLanguage && results.length === current.results.length
    && results.every((result, index) => {
      const previous = current.results[index];
      return translationResultKey(previous) === translationResultKey(result)
        && previous.revision === result.revision && previous.targetLanguage === result.targetLanguage
        && previous.translation === result.translation && previous.error === result.error;
    });
  return unchanged ? current : { ...incoming, results };
}
