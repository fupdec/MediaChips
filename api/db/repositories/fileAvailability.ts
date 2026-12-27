import {asc} from 'drizzle-orm'
import type {DrizzleClient} from '../client'
import {verifiedMediaCopies} from '../schema/mediaCopies'

export function findVerifiedCopyPaths(db: DrizzleClient): Array<{mediaId: number; path: string}> {
  return db.select({
    mediaId: verifiedMediaCopies.mediaId,
    path: verifiedMediaCopies.path,
  }).from(verifiedMediaCopies).orderBy(asc(verifiedMediaCopies.mediaId), asc(verifiedMediaCopies.id)).all()
}
