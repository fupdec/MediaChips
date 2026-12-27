import express, {type Express} from 'express'
import {z} from 'zod'
import type {ApiDb} from '../types/db'
import {confirmMergeProposal, dismissMergeProposal, listMergeProposals} from '../services/mediaMergeProposal'

export default function registerMediaMergeProposal(app: Express, db: ApiDb) {
  const router = express.Router()
  router.use((_req, res, next) => { res.setHeader('Cache-Control', 'no-store'); next() })
  router.get('/', (_req, res) => { res.json(listMergeProposals(db)) })
  router.post('/:id/dismiss', (req, res) => {
    res.json(dismissMergeProposal(db, z.string().uuid().parse(req.params.id)))
  })
  router.post('/:id/confirm', express.json(), async (req, res) => {
    try {
      const survivorId = z.object({survivorId: z.number().int().positive()}).strict().parse(req.body).survivorId
      res.json(await confirmMergeProposal(db, z.string().uuid().parse(req.params.id), survivorId))
    } catch (err) {
      const error = err as {status?: number; message?: string}
      res.status(error.status || 500).json({code: error.message || 'merge_failed'})
    }
  })
  app.use('/api/media-merge-proposals', router)
}
