import type {MediaCopy} from '@shared/mediaCopies'
import type {OriginalCopy} from '@shared/originalOperations'
import type {OriginalSourceLookup} from '@/services/typedApi/originalOperations'

export const COPY_PROVIDER_ICONS: Record<MediaCopy['provider'], string> = {local: 'mdi-harddisk', nas: 'mdi-server-network',
  gdrive: 'mdi-google-drive', dropbox: 'mdi-dropbox', onedrive: 'mdi-microsoft-onedrive'}

export type OriginalCopyChoice = {mediaId: number; copies: OriginalCopy[]; selected?: string}

/** Cards where the user has something to choose from. The card's own file is selected until another one is picked. */
export function copyChoices(lookups: OriginalSourceLookup[], chosen: Record<number, string>): OriginalCopyChoice[] {
  return lookups.filter(row => (row.copies?.length || 0) > 1).map(({mediaId, copies = []}) => ({mediaId, copies,
    selected: (copies.find(copy => copy.id === chosen[mediaId]) || copies.find(copy => copy.primary))?.id}))
}

/** Drops picks that no longer exist: a finished operation may have unlinked or replaced the file. */
export function validChoices(lookups: OriginalSourceLookup[], chosen: Record<number, string>): Record<number, string> {
  const copies = new Map(lookups.map(row => [row.mediaId, row.copies]))
  return Object.fromEntries(Object.entries(chosen).filter(([id, copyId]) => {
    const known = copies.get(Number(id))
    return !known || known.some(copy => copy.id === copyId)
  }))
}
