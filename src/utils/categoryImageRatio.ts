import type {Meta} from '@/types/stores'

const DEFAULT_IMAGE_RATIO = 3 / 4

/** Image aspect ratio (width / height) from the category settings. */
export function categoryImageRatio(meta?: Pick<Meta, 'imageAspectRatio'> | null): number {
  const ratio = Number(meta?.imageAspectRatio)
  return Number.isFinite(ratio) && ratio > 0 ? ratio : DEFAULT_IMAGE_RATIO
}
