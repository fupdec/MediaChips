import type {RequestHandler} from 'express'
import type {ProFeature} from '../../shared/proAccess'
import {canUseProFeature} from '../../api/services/proAccess'
import {parseDuplicatePolicy} from '../../shared/duplicateSimilarity'

/** Gate work, while keeping existing results, cancellation and cleanup accessible. */
export function proFeatureForRequest(method: string, path: string, body: any, databaseIds: string[] = []): ProFeature | null {
  const route = path.toLowerCase().replace(/\/+$/, '')
  if (method === 'DELETE' || /\/(?:cancel|logout|disconnect)$/.test(route)) return null
  if (route.startsWith('/api/task/')) {
    const task = route.slice('/api/task/'.length)
    if (/^(detectfacesformedia|matchfacesformedia|enrolltagfaces|streamfacedetection|streamfaceenrollment|streamfacematching|streamenrollmentqualityreport|downloadfacemodel|downloadfaceembedmodel)$/.test(task)) return 'faces'
    if (/^(downloadclipmodel|streamclipembeddingbackfill|visualsearchquicksample)$/.test(task)) return 'ai_search'
    if (/^(localaichat|localaitools|downloadlocalai)$/.test(task) || task === 'setlocalaienabled' && body?.enabled !== false) return 'ai_assistant'
    if (task === 'importmodel') return null // Query-dependent model selection is handled below.
    if (/^(duplicatedb|streammergelibrary)$/.test(task)) return 'multi_library'
  }
  if (/^\/api\/media\/(semanticsearch|similarbyclip)$/.test(route)) return 'ai_search'
  if (route === '/api/media/suggesttagsfromsimilar' && body?.method === 'clip') return 'ai_search'
  if (/^\/api\/(jellyfin|plex|emby)\//.test(route)) return 'media_servers'
  if (method === 'POST' && route === '/api/update-config' && Array.isArray(body?.databases) && body.databases.length > 1 && body.databases.some((entry: {id?: string}) => !databaseIds.includes(entry?.id || ''))) return 'multi_library'
  if (method === 'PUT' && route === '/api/setting/automaticimagetags') {
    try { if (JSON.parse(String(body?.value))?.enabled === true) return 'ai_search' } catch { /* Invalid settings are disabled. */ }
  }
  if (method === 'PUT' && route === '/api/setting/duplicatesimilaritypolicy' && parseDuplicatePolicy(body?.value).autoMerge) return 'duplicate_automerge'
  // Existing cards remain playable after trial; new connections, browsing and imports require Pro.
  if (/^\/api\/nas(?:\/|$)/.test(route) && !/\/media\//.test(route) && !route.endsWith('/image')) return 'nas_sources'
  if (/^\/api\/(drive|cloud-accounts)(?:\/|$)/.test(route)
    && !/\/media\//.test(route) && !/\/(status|configuration|oauth\/callback|oauth\/complete|oauth\/health|oauth\/cancel)$/.test(route)
    && !/\/files\/[^/]+\/stream$/.test(route)) return 'cloud_sources'
  if (method === 'PUT' && (route === '/api/drive/configuration' || /^\/api\/cloud-accounts\/[^/]+\/configuration$/.test(route))) return 'cloud_sources'
  if (method === 'POST' && /^\/api\/source-catalog\/(roots(?:\/[^/]+\/refresh)?|media\/[^/]+\/offline)$/.test(route)) return 'nas_sources'
  return null
}

export function createProFeatureMiddleware(allowed = canUseProFeature, databaseIds: () => string[] = () => []): RequestHandler {
  return (req, res, next) => {
    let feature = proFeatureForRequest(req.method, req.path, req.body, databaseIds())
    if (req.path.toLowerCase() === '/api/task/importmodel') {
      feature = req.query.kind === 'clip' ? 'ai_search' : req.query.kind === 'localAi' ? 'ai_assistant' : 'faces'
    }
    if (!feature || allowed(feature)) return next()
    res.status(403).json({code: 'pro_required', feature, message: 'This feature requires Pro access.'})
  }
}
