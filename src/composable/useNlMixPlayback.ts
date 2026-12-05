import {ref, type Ref} from 'vue'
import {setNotification} from '@/services/notificationService'
import {
  formatNlMixSeekTime,
  nlMixSourceMessageKey,
  playNlPlaylistMix,
  resolveNlPlaylistMix,
  saveNlPlaylistMix,
} from '@/services/nlPlaylistMix'
import {useOpenMediaList} from '@/utils/openMediaList'

type Translate = (key: string, params?: Record<string, string | number>) => string

/**
 * "Play as mix" of the search palette: turns the typed phrase into a playlist, plays it and offers to show the
 * list or save it as a playlist.
 */
export function useNlMixPlayback(options: {
  t: Translate
  query: Readonly<Ref<string>>
  /** Media type the mix is limited to, if any. */
  mediaTypeId: () => number | null | undefined
  /** Called once there is something to play (the palette closes). */
  onStart: () => void
}) {
  const {t} = options
  const {openMediaList} = useOpenMediaList()
  const busy = ref(false)

  async function playAsMix() {
    const q = options.query.value.trim()
    if (!q || busy.value) return

    busy.value = true
    try {
      const mix = await resolveNlPlaylistMix(q, {
        mediaTypeId: options.mediaTypeId(),
      })
      if (!mix.videos.length) {
        setNotification({
          type: 'info',
          title: t('globalSearch.play_mix'),
          text: t('playlists.mix_empty'),
        })
        return
      }

      options.onStart()

      const {played, seekTime} = await playNlPlaylistMix(mix)
      if (!played) {
        setNotification({
          type: 'error',
          title: t('globalSearch.play_mix'),
          text: t('playlists.preparing_playback_failed'),
        })
        return
      }

      setNotification({
        type: 'success',
        title: t('globalSearch.play_mix'),
        text: [
          t(`playlists.${nlMixSourceMessageKey(mix.source)}`),
          seekTime > 0
            ? t('playlists.mix_playing_at', {count: mix.videos.length, time: formatNlMixSeekTime(seekTime)})
            : t('playlists.mix_playing', {count: mix.videos.length}),
        ].join(' · '),
        icon: 'playlist-music',
        timeout: 10000,
        actions: [
          {
            id: 'nl-mix-show-list',
            text: t('playlists.mix_show_list'),
            icon: 'view-grid-outline',
            action: () => {
              void openMediaList({
                mediaTypeId: options.mediaTypeId() ?? undefined,
                ids: mix.ids,
                filters: mix.filters.length ? mix.filters : undefined,
                scope: {kind: 'semantic', label: mix.phrase},
              })
            },
            hide: true,
          },
          {
            id: 'nl-mix-save',
            text: t('playlists.mix_save'),
            icon: 'content-save-outline',
            action: async () => {
              try {
                const saved = await saveNlPlaylistMix(mix)
                setNotification({
                  type: 'success',
                  title: t('playlists.mix_save'),
                  text: saved.kind === 'smart'
                    ? t('playlists.mix_saved_smart', {name: saved.name})
                    : t('playlists.mix_saved_static', {name: saved.name}),
                })
              } catch (error) {
                setNotification({
                  type: 'error',
                  title: t('playlists.mix_save'),
                  text: error instanceof Error ? error.message : String(error),
                })
              }
            },
            hide: true,
          },
        ],
      })
    } catch (error) {
      console.error('Play as mix failed:', error)
      setNotification({
        type: 'error',
        title: t('globalSearch.play_mix'),
        text: error instanceof Error ? error.message : String(error),
      })
    } finally {
      busy.value = false
    }
  }

  return {busy, playAsMix}
}
