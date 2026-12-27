export type LocationOutcome = 'known' | 'copy' | 'moved' | 'duplicate-cards' | 'new' | 'ambiguous'

export type LocationClassificationInput = {
  /** Card that already owns this exact path, if any. */
  pathOwnerId: number | null
  /** Cards whose content matches the found file. */
  matchingCardIds: number[]
  /** Matching cards that still have at least one readable location. */
  liveReferenceIds: number[]
  /** Size or hash candidates that could not be checked. */
  unavailableCandidateIds?: number[]
}

/** Classify a found location without attaching, merging or rewriting paths. */
export function classifyFoundLocation(input: LocationClassificationInput): LocationOutcome {
  if (input.pathOwnerId != null) return 'known'
  const matches = [...new Set(input.matchingCardIds)]
  const unavailable = [...new Set(input.unavailableCandidateIds || [])]
  if (matches.length > 1) return 'duplicate-cards'
  if (unavailable.length) return 'ambiguous'
  if (!matches.length) return 'new'
  return input.liveReferenceIds.includes(matches[0]) ? 'copy' : 'moved'
}
