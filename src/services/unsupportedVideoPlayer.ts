import {setOption} from '@/services/settingsService'
import {canOpenSeparatePlayer} from '@/utils/playerWindow'

const OPTIONS = {
  separate: {always: 'open_player_in_separate_window', unsupported: 'openUnsupportedVideoInSeparateWindow'},
  system: {always: 'isPlayVideoInSystemPlayer', unsupported: 'openUnsupportedVideoInSystemPlayer'},
} as const

type ExternalPlayer = keyof typeof OPTIONS

// A browser cannot use the separate window, so it must not reset the desktop app's choice.
const clear = (player: ExternalPlayer, scope: 'always' | 'unsupported') => {
  if (player === 'separate' && !canOpenSeparatePlayer()) return
  void setOption('0', OPTIONS[player][scope])
}

/** Every video goes to one player only, so enabling it drops both choices of the other one. */
export function setAlwaysUsePlayer(player: ExternalPlayer, enabled: boolean): void {
  void setOption(enabled ? '1' : '0', OPTIONS[player].always)
  if (!enabled) return
  const other = player === 'separate' ? 'system' : 'separate'
  clear(other, 'always')
  clear(other, 'unsupported')
}

/** An unsupported video opens in one place only, so choosing one player turns the other choice off. */
export function setUnsupportedVideoPlayer(player: ExternalPlayer, enabled: boolean): void {
  void setOption(enabled ? '1' : '0', OPTIONS[player].unsupported)
  if (!enabled) return
  clear(player === 'separate' ? 'system' : 'separate', 'unsupported')
  // "Always system" would win over this choice. "Always separate window" may stay: it then takes the rest.
  if (player === 'separate') clear('system', 'always')
}
