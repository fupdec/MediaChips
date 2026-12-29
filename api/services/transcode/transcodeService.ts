import type {Request, Response} from 'express'
import fs from 'fs'
import path from 'path'
import { ffprobe, ffprobePlayability, resolveFfprobeDuration } from '../../utils/ffmpeg'
import { resolveSphericalVrMode } from '../../utils/sphericalVideo'
import { findPrimaryVideoStream, isUsableDuration } from '../../utils/ffprobeMath'
import { resolveToneMapFilter } from '../../utils/toneMap'
import {analyzeProbeResult, areCodecsBrowserCompatible} from './codecCompatibility'
import { needsBrowserRemuxForMp4 } from './mp4ContainerLayout'
import {
  resolveExistingCache,
  getCacheStats,
  clearCache,
  trimCacheToLimit,
} from './transcodeCache'
import {ensureProgressiveRemux, lookupRemuxCache} from './remuxCache'
import {
  getTranscodeSettings,
  isTranscodeEnabled,
  getMaxHeight,
} from './transcodeSettings'
import { createLiveStreamRegistry } from './liveStreamTranscode'
import {
  getChunkDuration,
} from './liveStreamChunk'
import {
  buildMissingPlaybackPlan,
  isPlayabilityProbeIncomplete,
  resolveLiveStreamCopyCodecs,
  resolvePlaybackPlanFromPlayability,
  type PlaybackPlan,
  type PlayabilityResult,
} from './playbackPlanResolve'

const AUDIO_EXTENSIONS = new Set([
  '.mp3', '.wav', '.flac', '.ogg', '.m4a', '.aac', '.opus', '.wma',
])

interface TranscodeManagerOptions {
  databasesPath: string
  getActiveDbId: () => string | null | undefined
  db: Parameters<typeof getTranscodeSettings>[0]
}

interface StreamLiveOptions {
  startTime?: number
  audioOnly?: boolean
  maxHeight?: number | null
  copyCodecs?: boolean
  accurateSeek?: boolean
  settings?: Awaited<ReturnType<typeof getTranscodeSettings>>
  transcodeEnabled?: boolean
}

function isAudioFilePath(filePath: string | null | undefined): boolean {
  const ext = path.extname(filePath || '').toLowerCase()
  return AUDIO_EXTENSIONS.has(ext)
}

function createTranscodeManager({databasesPath, getActiveDbId, db}: TranscodeManagerOptions) {
  const playabilityCache = new Map<string, PlayabilityResult>()
  const playabilityInFlight = new Map<string, Promise<PlayabilityResult>>()
  const PLAYABILITY_CACHE_MAX = 500
  const liveStreams = createLiveStreamRegistry()

  function getPlayabilityCacheKey(filePath: string, stat: {mtimeMs: number; size: number}): string {
    return `${filePath}|${stat.mtimeMs}|${stat.size}`
  }

  function setPlayabilityCacheEntry(cacheKey: string, result: PlayabilityResult): void {
    if (playabilityCache.has(cacheKey)) {
      playabilityCache.delete(cacheKey)
    }
    playabilityCache.set(cacheKey, result)

    while (playabilityCache.size > PLAYABILITY_CACHE_MAX) {
      const oldestKey = playabilityCache.keys().next().value as string | undefined
      if (!oldestKey) break
      playabilityCache.delete(oldestKey)
    }
  }

  async function analyzePlayability(filePath: string): Promise<PlayabilityResult> {
    if (!filePath || !fs.existsSync(filePath)) {
      return {playable: false, reason: 'missing', videoCodec: null, audioCodec: null, duration: 0}
    }

    const stat = fs.statSync(filePath)
    const cacheKey = getPlayabilityCacheKey(filePath, stat)

    const cached = playabilityCache.get(cacheKey)
    if (cached) {
      return cached
    }

    const inFlight = playabilityInFlight.get(cacheKey)
    if (inFlight) return inFlight

    const probePromise = (async (): Promise<PlayabilityResult> => {
      const audioOnly = isAudioFilePath(filePath)
      const extension = path.extname(filePath).toLowerCase()

      // Probe every container: skipping MKV hid unsupported audio tracks and
      // made it impossible for the client to avoid silent native playback.
      let probe = await ffprobePlayability(filePath)
      if (isPlayabilityProbeIncomplete(probe, {audioOnly})) {
        probe = await ffprobe(filePath)
      }

      let duration = Number(probe.format?.duration || 0)
      if (!isUsableDuration(duration)) {
        duration = Number(await resolveFfprobeDuration(filePath, probe.format?.duration) || 0)
      }
      const analyzed = analyzeProbeResult(probe, filePath, {audioOnly})
      let needsRemux = false
      let reason = analyzed.reason

      const mayNeedRemux = Boolean(analyzed.playable && !audioOnly
        && (extension === '.mp4' || extension === '.m4v'))
      if (mayNeedRemux && needsBrowserRemuxForMp4(filePath)) {
        needsRemux = true
        reason = 'container_layout'
      }

      const rawFormatName = (probe.format as {format_name?: unknown} | undefined)?.format_name
      const formatName = typeof rawFormatName === 'string' ? rawFormatName : null
      const videoStream = findPrimaryVideoStream(probe.streams)
      const colorTransfer = videoStream?.color_transfer
      const remuxable = !analyzed.playable
        && analyzed.reason === 'container'
        && areCodecsBrowserCompatible(analyzed.videoCodec, analyzed.audioCodec)

      const result: PlayabilityResult = {
        playable: analyzed.playable,
        reason,
        videoCodec: analyzed.videoCodec ?? null,
        audioCodec: analyzed.audioCodec ?? null,
        duration,
        needsRemux,
        container: formatName,
        remuxable,
        colorTransfer: typeof colorTransfer === 'string' ? colorTransfer : null,
        vrMode: audioOnly ? null : resolveSphericalVrMode(videoStream),
      }
      setPlayabilityCacheEntry(cacheKey, result)
      return result
    })()

    playabilityInFlight.set(cacheKey, probePromise)
    try {
      return await probePromise
    } finally {
      playabilityInFlight.delete(cacheKey)
    }
  }

  function scheduleLayoutRemux(filePath: string, settings: Awaited<ReturnType<typeof getTranscodeSettings>>) {
    const dbId = getActiveDbId()
    if (!dbId) return null
    return ensureProgressiveRemux({
      databasesPath,
      dbId,
      filePath,
      maxCacheGb: Number(settings.transcodeCacheMaxGb),
    })
  }

  async function getPlaybackPlan(filePath: string, options: Record<string, unknown> = {}): Promise<PlaybackPlan> {
    const settings = (options.settings as Awaited<ReturnType<typeof getTranscodeSettings>> | undefined)
      || await getTranscodeSettings(db)
    const transcodeEnabled = (options.transcodeEnabled as boolean | undefined) ?? isTranscodeEnabled(settings)

    if (!filePath || !fs.existsSync(filePath)) {
      return buildMissingPlaybackPlan()
    }

    const playability = await analyzePlayability(filePath)
    const dbId = getActiveDbId()
    if (dbId) trimCacheToLimit(databasesPath, dbId, Number(settings.transcodeCacheMaxGb))
    return resolvePlaybackPlanFromPlayability({playability, transcodeEnabled})
  }

  async function resolveStreamPath(
    filePath: string,
    source = 'auto',
    options: Record<string, unknown> = {},
  ) {
    // Hover / explicit direct must not wait on ffprobe — that alone was 0.5–2s
    // per card on NAS and stacked behind the previous preview's layout scan.
    if (source === 'direct') {
      const directPlan: PlaybackPlan = {
        mode: 'direct',
        transcodeRequired: false,
        transcodeStatus: 'none',
        progress: 100,
        error: null,
        reason: null,
      }
      return {filePath, contentType: null, plan: directPlan}
    }

    const settings = (options.settings as Awaited<ReturnType<typeof getTranscodeSettings>> | undefined)
      || await getTranscodeSettings(db)
    const transcodeEnabled = (options.transcodeEnabled as boolean | undefined) ?? isTranscodeEnabled(settings)
    const plan = await getPlaybackPlan(filePath, {settings, transcodeEnabled})

    if (plan.mode === 'direct') {
      if (plan.reason === 'container_layout' || plan.playability?.needsRemux) {
        const dbId = getActiveDbId()
        if (dbId) {
          const cached = lookupRemuxCache(databasesPath, dbId, filePath)
          if (cached?.ready) {
            return {filePath: cached.outputPath, contentType: 'video/mp4', plan}
          }
          // A layout warning alone is not a playback failure. Build a disk
          // copy only after the client actually requests a fallback stream.
        }
      }
      return {filePath, contentType: null, plan}
    }

    return {filePath: null, contentType: null, plan}
  }

  async function streamLive(
    req: Request,
    res: Response,
    filePath: string,
    options: StreamLiveOptions = {},
  ): Promise<void> {
    const settings = options.settings || await getTranscodeSettings(db)
    // Use the exact requested start. Chunk-aligning forced the client to seek
    // inside a non-seekable fMP4 pipe, which silently stayed at t=0 (up to ~30s early).
    const streamStart = Math.max(0, Number(options.startTime) || 0)
    const audioOnly = options.audioOnly ?? isAudioFilePath(filePath)
    const maxHeight = options.maxHeight ?? getMaxHeight(settings)
    const dbId = getActiveDbId()
    if (!dbId) {
      res.status(404).json({message: 'No active database'})
      return
    }
    const cacheInfo = resolveExistingCache(databasesPath, dbId, filePath)

    if (!cacheInfo) {
      res.status(404).json({message: 'Source file not found'})
      return
    }

    const playability = await analyzePlayability(filePath)
    const fileDuration = Number(playability.duration || 0)
    // Short windows only: encoding to EOF made every seek/scrub re-encode the
    // whole remainder and look like endless transcoding while browsing.
    const chunkDuration = getChunkDuration({
      chunkStart: streamStart,
      fileDuration,
    })
    // Never stream-copy pathological MP4 layouts: Chromium plays audio with a black frame.
    // Also skip copy when starting mid-file — copy can only cut on keyframes and lands early.
    const copyCodecs = resolveLiveStreamCopyCodecs({
      requestedCopy: Boolean(options.copyCodecs),
      playable: playability.playable,
      needsRemux: playability.needsRemux,
      remuxable: playability.remuxable,
      streamStart,
    })

    // Live fallback for layout issues also warms the progressive remux cache.
    if (playability.needsRemux) {
      scheduleLayoutRemux(filePath, settings)
    }

    // Do not probe keyframes or decode-from-zero for "accurate" starts — both add
    // multi-second (sometimes multi-minute) latency before the first frame.
    liveStreams.pipeLiveTranscode(req, res, {
      streamKey: cacheInfo.cacheKey,
      inputPath: filePath,
      startTime: streamStart,
      duration: chunkDuration,
      audioOnly,
      maxHeight: copyCodecs ? null : maxHeight,
      copyCodecs,
      audioCodec: playability.audioCodec,
      toneMap: copyCodecs || audioOnly ? null : await resolveToneMapFilter(playability.colorTransfer),
    })
  }

  function stopLiveStream(filePath: string): boolean {
    const dbId = getActiveDbId()
    if (!dbId || !filePath) return false

    const cacheInfo = resolveExistingCache(databasesPath, dbId, filePath)
    if (!cacheInfo) return false

    liveStreams.stopStream(cacheInfo.cacheKey)
    return true
  }

  function stopAllLiveStreams(): boolean {
    liveStreams.stopAll()
    return true
  }

  async function getTranscodeStatus(filePath: string) {
    const plan = await getPlaybackPlan(filePath)
    return {
      mode: plan.mode,
      transcodeRequired: plan.transcodeRequired,
      transcodeEnabled: plan.transcodeEnabled ?? true,
      streamPlayback: plan.streamPlayback ?? plan.mode === 'stream',
      status: plan.transcodeStatus,
      progress: plan.progress,
      error: plan.error,
      reason: plan.reason,
    }
  }

  return {
    analyzePlayability,
    getPlaybackPlan,
    resolveStreamPath,
    streamLive,
    stopLiveStream,
    stopAllLiveStreams,
    getTranscodeStatus,
    clearCacheForActiveDb() {
      const dbId = getActiveDbId()
      if (!dbId) return {removed: 0, bytes: 0}
      return clearCache(databasesPath, dbId)
    },
    async getCacheStatsForActiveDb() {
      const dbId = getActiveDbId()
      if (!dbId) return {bytes: 0, files: 0, entries: 0}
      const settings = await getTranscodeSettings(db)
      trimCacheToLimit(databasesPath, dbId, Number(settings.transcodeCacheMaxGb))
      return getCacheStats(databasesPath, dbId)
    },
  }
}

export { createTranscodeManager, isAudioFilePath }
