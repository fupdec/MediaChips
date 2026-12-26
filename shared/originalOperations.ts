import {z} from 'zod'
import type {MediaCopy} from './mediaCopies'

export const OriginalTargetSchema = z.object({
  connectionId: z.union([z.string().uuid(), z.literal('google-drive')]).optional(),
  key: z.string().min(1).max(4096),
  name: z.string().min(1).max(255).refine(value => !/[\/\\\x00-\x1f]/.test(value) && value !== '.' && value !== '..').optional(),
}).strict()
export const OriginalOperationSchema = z.object({
  kind: z.enum(['download', 'transfer', 'rename', 'mkdir', 'upload', 'move', 'delete']),
  mediaId: z.number().int().positive().optional(),
  /** File of the card to work with; the card's own file when omitted. */
  copyId: z.string().min(1).max(200).optional(),
  target: OriginalTargetSchema.optional(),
  conflict: z.enum(['fail', 'skip', 'keep-both']).default('fail'),
  uploadSize: z.number().int().min(0).max(1024 ** 4).optional(),
  confirmDelete: z.literal(true).optional(),
  undoMove: z.object({jobId: z.string().uuid(), itemId: z.string().uuid()}).strict().optional(),
  organize: z.object({
    group: z.string().min(1).max(100).optional(),
    root: z.string().min(1).max(4096),
    source: z.string().min(1).max(4096),
  }).strict().optional(),
  removeSource: z.boolean().optional(),
}).strict().superRefine((item, ctx) => {
  if (!['mkdir', 'upload'].includes(item.kind) && !item.mediaId) ctx.addIssue({code: 'custom', message: 'mediaId required'})
  if (item.undoMove && (item.organize || item.kind !== 'move' || item.copyId || item.target?.connectionId || item.conflict !== 'fail')) {
    ctx.addIssue({code: 'custom', message: 'Undo requires a non-overwriting local move'})
  }
  if (item.organize && (item.kind !== 'move' || item.copyId || item.target?.connectionId)) {
    ctx.addIssue({code: 'custom', message: 'Tag organization requires a local card move'})
  }
  if (item.copyId && !item.mediaId) ctx.addIssue({code: 'custom', message: 'copyId requires mediaId'})
  if (item.kind !== 'delete' && !item.target) ctx.addIssue({code: 'custom', message: 'target required'})
  if (item.kind === 'delete' && !item.confirmDelete) ctx.addIssue({code: 'custom', message: 'Explicit original deletion confirmation required'})
  if (item.kind === 'upload' && item.uploadSize === undefined) ctx.addIssue({code: 'custom', message: 'uploadSize required'})
  if (item.kind === 'download' && item.target?.connectionId) ctx.addIssue({code: 'custom', message: 'Downloads require a local destination on the server'})
  if (item.removeSource && item.kind !== 'transfer') ctx.addIssue({code: 'custom', message: 'removeSource is only valid for transfers'})
  if (item.removeSource && !item.confirmDelete) ctx.addIssue({code: 'custom', message: 'Explicit source deletion confirmation required'})
})
/** Upper bound of one server job; bigger selections are sent as several jobs. */
export const ORIGINAL_BATCH_MAX_ITEMS = 500
export const OriginalBatchSchema = z.object({
  items: z.array(OriginalOperationSchema).min(1).max(ORIGINAL_BATCH_MAX_ITEMS),
  /** Items do not depend on each other: a problem with one file does not hold back the rest. */
  continueOnError: z.boolean().optional(),
}).strict()
export type OriginalOperation = z.infer<typeof OriginalOperationSchema>
export type OriginalTarget = z.infer<typeof OriginalTargetSchema>
/** A selectable file of a card. `primary` is the one the card itself points to. */
export type OriginalCopy = MediaCopy & {primary: boolean; name?: string; size?: number}
export type OriginalItem = OriginalOperation & {
  id: string
  state: 'pending' | 'running' | 'failed' | 'completed' | 'skipped'
  phase: 'pending' | 'prepared' | 'mutating' | 'published' | 'linked' | 'removed'
  bytes: number
  total: number
  error?: string
  source?: OriginalTarget
  sourcePath?: string
  version?: string
  digest?: string
  readyUpload?: boolean
  localLink?: boolean
  moveReceipt?: {file: string; from: string; to: string}
  /** Hashes cover consecutive 8 MiB blocks (the final block may be shorter). */
  resume?: {sourceVersion: string; sourceSize: number; bytes: number; blocks: string[]}
  drive?: {fileId?: string; parentId: string; name: string; checksum?: string; sourceName?: string; etag?: string;
    uploadSession?: string; uploadBytes?: number; spoolVersion?: string}
  transfer?: {upload: OriginalItem; destination?: OriginalTarget; destinationVersion?: string}
}
export type OriginalJob = {
  id: string
  state: 'queued' | 'awaiting_upload' | 'running' | 'failed' | 'completed' | 'interrupted'
  createdAt: string
  items: OriginalItem[]
  continueOnError?: boolean
  connectionVersions?: Record<string, string>
}
