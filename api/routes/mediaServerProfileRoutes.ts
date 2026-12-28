import type {Router} from 'express'
import {z} from 'zod'
import {mediaServerProfiles, type MediaServerProvider} from '../services/mediaServerProfiles'
import type {ApiDb} from '../types/db'

/** Saved Plex, Jellyfin and Emby servers. Shared by the built-in routes and the packaged plugins. */
export function registerMediaServerProfileRoutes(router: Router, db: ApiDb, provider: MediaServerProvider) {
  router.get('/profiles', (_req, res) => {
    res.setHeader('Cache-Control', 'private, no-store')
    res.json(mediaServerProfiles(db, provider)?.list() || [])
  })
  router.delete('/profiles/:id', (req, res) => {
    const id = z.string().uuid().safeParse(req.params.id)
    if (!id.success) {
      res.status(400).json({code: 'invalid_request', message: 'Invalid media server profile.'})
      return
    }
    try {
      mediaServerProfiles(db, provider)?.remove(id.data)
      res.json({ok: true})
    } catch {
      res.status(500).json({code: 'profile_remove_failed', message: 'Could not delete the saved server.'})
    }
  })
}
