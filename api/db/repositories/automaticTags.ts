import {inArray} from 'drizzle-orm'
import type {DrizzleClient} from '../client'
import {automaticTagAssignments} from '../schema/automaticTags'

/** Retain old identities for Undo, while ensuring merged predictions never become examples. */
export function copyAutomaticTagEvidence(
  db: Pick<DrizzleClient, 'select' | 'insert'>,
  field: 'mediaId' | 'tagId',
  sourceIds: number[],
  survivorId: number,
) {
  if (!sourceIds.length) return
  const rows = db.select().from(automaticTagAssignments)
    .where(inArray(automaticTagAssignments[field], sourceIds)).all()
  for (const row of rows) {
    db.insert(automaticTagAssignments).values({...row, [field]: survivorId}).onConflictDoNothing().run()
  }
}
