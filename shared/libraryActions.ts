import {z} from 'zod'
import type {OriginalOperation} from './originalOperations'

/** A ready action = which cards (`scope`) + what to do with them (`steps`). Any scope works with any steps. */

export const LibraryActionScopeSchema = z.object({
  mediaTypeId: z.number().int().positive(),
  /** Words from names, folders, tags and synonyms; also by ear, in another alphabet or with a typo. */
  text: z.string().max(500).optional(),
  filters: z.array(z.object({
    param: z.union([z.string(), z.number()]),
    type: z.string(),
    cond: z.string(),
    val: z.unknown().optional(),
  })).max(50).default([]),
  filtersJoin: z.enum(['and', 'or']).default('and'),
  /** Only these cards, e.g. the current selection. */
  ids: z.array(z.number().int().positive()).max(1_000_000).optional(),
})

export const LibraryActionStepSchema = z.union([
  /** Edit types of the bulk editor: 1 clears, 2 replaces, 3 adds tags, 4 removes tags. */
  z.object({kind: z.literal('field'), field: z.enum(['rating', 'favorite', 'views']), editType: z.union([z.literal(1), z.literal(2)]), value: z.unknown().optional()}),
  z.object({kind: z.literal('meta'), metaId: z.number().int().positive(), editType: z.number().int().min(1).max(4), value: z.unknown().optional()}),
  z.object({kind: z.literal('rating_shift'), delta: z.number().min(-5).max(5).multipleOf(0.5)}),
  /** Adds existing tags whose name or synonym occurs in the file name or is a folder of the file. */
  z.object({kind: z.literal('tags_from'), source: z.enum(['name', 'folder']), metaId: z.number().int().positive().optional()}),
  z.object({kind: z.literal('rename'), mode: z.literal('template'), template: z.string().min(1).max(500)}),
  z.object({kind: z.literal('rename'), mode: z.literal('replace'), find: z.string().min(1).max(255), replace: z.string().max(255)}),
  z.object({kind: z.literal('rename'), mode: z.enum(['clean', 'lower', 'upper', 'title'])}),
  z.object({kind: z.literal('move'), folder: z.string().min(1).max(4096), subfolders: z.string().max(500).optional()}),
  z.object({kind: z.literal('playlist')}),
  z.object({kind: z.literal('trash')}),
])

export const LibraryActionPreviewRequestSchema = z.object({
  scope: LibraryActionScopeSchema,
  steps: z.array(LibraryActionStepSchema).max(50).default([]),
})
export const LibraryActionApplyRequestSchema = z.object({id: z.string().uuid()})

export type LibraryActionScope = z.infer<typeof LibraryActionScopeSchema>
export type LibraryActionStep = z.infer<typeof LibraryActionStepSchema>
export type LibraryActionPreviewRequest = z.input<typeof LibraryActionPreviewRequestSchema>

/** Why some of the found cards stay as they are. */
export type LibraryActionSkipReason = 'unchanged' | 'remote' | 'exists' | 'invalid'

export type LibraryActionPreview = {
  /** Null when there is nothing to apply. */
  id: string | null
  matched: number
  total: number
  skipped: Partial<Record<LibraryActionSkipReason, number>>
  /** First cards; `to` is the new name, path or the tags to be added. */
  items: Array<{id: number; name: string; to?: string}>
  /** The name that was used instead of `scope.text`. */
  searchedFor?: string
}

export type LibraryActionResult =
  | {kind: 'applied'; updated: number}
  /** The client runs these through the jobs it already has, with progress and undo. */
  | {kind: 'files'; operations: OriginalOperation[]}
  | {kind: 'cards'; action: 'show' | 'playlist' | 'trash'; ids: number[]}

/** Steps that cannot be combined with other ones: the outcome would depend on the order. */
export const EXCLUSIVE_STEPS: ReadonlySet<LibraryActionStep['kind']> = new Set(['rename', 'move', 'playlist', 'trash'])

/** Placeholders of the rename template and of subfolders; `{tags:Category}` takes the tags of a category. */
export const LIBRARY_ACTION_TOKENS = ['name', 'n', 'date', 'year', 'month', 'rating', 'resolution', 'folder', 'id'] as const
