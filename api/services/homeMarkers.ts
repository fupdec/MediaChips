import type { ApiDb } from '../types/db'
import { createMarksRepository } from '../db/repositories/marks'

async function getRandomMarks(db: ApiDb, limit = 8) {
  const marksRepo = createMarksRepository(db.drizzle)
  const total = marksRepo.countAll()
  if (!total) return []

  const safeLimit = Math.min(Math.max(Number(limit) || 8, 1), 16, total)
  return marksRepo.findRandomWithRelations(safeLimit)
}

export { getRandomMarks }
