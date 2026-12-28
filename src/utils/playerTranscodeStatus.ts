export interface TranscodePlayerState {
  active?: boolean
  playbackError?: boolean
  usesLiveTranscode?: boolean
  liveTranscodeStarted?: boolean
  isLiveStreamSeeking?: boolean
  isStreamWaiting?: boolean
  transcodeError?: string | null
  transcodeStatus?: string
}

export interface TranscodePlayerStatus {
  text: string
  icon: string
}

type TranslateFn = (key: string) => string

/** Preparing or buffering live transcode — show the loading indicator in the player status notification. */
export function isTranscodeBusy(state: TranscodePlayerState | null | undefined): boolean {
  if (!state?.active || state.playbackError || !state.usesLiveTranscode) return false
  if (state.transcodeStatus === 'error') return false
  return !state.liveTranscodeStarted || Boolean(state.isLiveStreamSeeking) || Boolean(state.isStreamWaiting)
}

export function getTranscodePlayerStatus(
  state: TranscodePlayerState | null | undefined,
  t: TranslateFn,
): TranscodePlayerStatus | null {
  if (!state?.active || state.playbackError) return null

  const {
    usesLiveTranscode,
    liveTranscodeStarted,
    isLiveStreamSeeking,
    isStreamWaiting,
    transcodeError,
    transcodeStatus,
  } = state

  if (transcodeStatus === 'error' && transcodeError) {
    return {
      text: `${t('player.transcode_error')}: ${transcodeError}`,
      icon: 'alert',
    }
  }

  if (!usesLiveTranscode) return null

  if (isLiveStreamSeeking || isStreamWaiting) {
    return {
      text: t('player.transcode_buffering'),
      icon: 'cached',
    }
  }

  if (!liveTranscodeStarted) {
    return {
      text: t('player.transcode_preparing'),
      icon: 'video',
    }
  }

  return null
}

interface RemoteConnectionState {
  webVideoLoading: boolean
  isWebVideo: boolean
  usesCopySource: boolean
  nativeEngine: boolean
  isStreamWaiting: boolean
  mediaOpening: boolean
  paused: boolean
}

export function getRemoteConnectionStatus(state: RemoteConnectionState, speed: number | null, t: TranslateFn): string {
  const buffering = (state.isWebVideo || state.usesCopySource || state.nativeEngine)
    && state.isStreamWaiting && (state.mediaOpening || !state.paused)
  if (!state.webVideoLoading && !buffering) return ''

  const label = t(state.webVideoLoading ? 'player.remote_connecting' : 'player.remote_buffering')
  if (speed == null) return label
  const unit = speed >= 1024 * 1024 ? 'MB' : 'KB'
  const value = speed / (unit === 'MB' ? 1024 * 1024 : 1024)
  return `${label} · ${value.toFixed(1)} ${unit}/s`
}
