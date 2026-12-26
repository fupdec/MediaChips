import type {InjectionKey, Ref} from 'vue'
import type {MediaCopy} from '@shared/mediaCopies'

// The slotted file list owns the live API response, including attach/detach updates.
export const additionalFileCountKey: InjectionKey<Ref<number>> = Symbol('additionalFileCount')

export function mediaFileGroups(files: MediaCopy[], standalone = false) {
  const main = files.find(file => file.primary)
  // Older servers may omit the primary flag. Never infer it from playback preference.
  if (standalone || !main || files.length < 2) return [{title: '', files}]
  return [
    {title: '', files: [main]},
    {title: 'copies.title', files: files.filter(file => file !== main)},
  ]
}
