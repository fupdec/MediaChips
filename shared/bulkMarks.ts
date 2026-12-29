import {z} from 'zod'
import {BOOKMARK_ICON_PRESETS} from './markIcons'

export const bulkMarksSchema = z.object({
  ids: z.array(z.number().int().positive()).min(1),
  icon: z.enum(BOOKMARK_ICON_PRESETS).optional(),
  text: z.string().trim().min(1).optional(),
  tagId: z.number().int().positive().optional(),
}).strict().refine(({icon, text, tagId}) => tagId ? !icon && !text : Boolean(icon || text))

export type BulkMarksRequest = z.infer<typeof bulkMarksSchema>
