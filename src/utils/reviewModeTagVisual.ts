import {resolveTagChipColor} from '@shared/tagChipColor'
import {getTagChipTextColor} from '@/services/formatUtils'
import {toChipVariant, type ChipVariant} from '@/utils/chipVariant'
import {isNearWhiteColor} from '@/utils/headerColorUtils'

export type ReviewTagVisualInput = {
  tagColor?: string | null
  metaColorEnabled?: boolean | null
  chipVariant?: unknown
}

export type ReviewAssignedChipVisual = {
  color?: string
  variant: ChipVariant
  style?: Record<string, string>
  className: string
}

export type ReviewDockTagVisual = {
  colored: boolean
  style: Record<string, string>
  className: string
}

function resolvedColor(input: ReviewTagVisualInput): string | undefined {
  return resolveTagChipColor(input.metaColorEnabled, input.tagColor)
}

function chipVariant(input: ReviewTagVisualInput): ChipVariant {
  return toChipVariant(input.chipVariant) ?? 'flat'
}

/**
 * Card-matching bind for assigned-tag v-chips in Review Mode.
 * When muted, keeps a soft accent tint like cards (`tag-chip--muted`).
 */
export function buildReviewAssignedChipVisual(
  input: ReviewTagVisualInput,
  options: {muted?: boolean} = {},
): ReviewAssignedChipVisual {
  const variant = chipVariant(input)
  const color = resolvedColor(input)
  const colored = Boolean(color)
  const light = colored && isNearWhiteColor(color)
  const muted = Boolean(options.muted)
  const textColor = colored ? getTagChipTextColor(color, variant) : undefined
  return {
    color: muted ? undefined : (colored ? color : undefined),
    variant: muted ? 'flat' : (colored ? variant : 'tonal'),
    style: muted
      ? {'--card-tag-accent': color || 'rgb(var(--v-theme-on-surface))'}
      : (textColor ? {color: textColor} : undefined),
    className: [
      muted ? 'tag-chip--muted' : undefined,
      colored ? 'tag-chip--colored' : undefined,
      light && !muted ? 'tag-chip--light' : undefined,
    ].filter(Boolean).join(' '),
  }
}

/**
 * Inline styles for the Q–O dock buttons: glass pills with an optional
 * colored border (card tag color), matching the earlier Review Mode look.
 */
export function buildReviewDockTagVisual(
  input: ReviewTagVisualInput,
  options: {assigned?: boolean; focus?: boolean} = {},
): ReviewDockTagVisual {
  const color = resolvedColor(input)
  const colored = Boolean(color)
  const style: Record<string, string> = {}
  if (colored && color) {
    style.borderColor = color
  }
  return {
    colored,
    style,
    className: [
      colored ? 'review-mode__tag--colored' : undefined,
      options.assigned ? 'review-mode__tag--on' : undefined,
      options.focus ? 'review-mode__tag--focus' : undefined,
    ].filter(Boolean).join(' '),
  }
}
