import {usePlayerStore} from '@/stores/player'
import {useDialogsStore} from '@/stores/dialogs'
import {useAppStore} from '@/stores/app'
import {keyboardRatingText, useKeyboardRating} from '@/composable/useKeyboardRating'

export function usePlayerKeyboardRating() {
  const player = usePlayerStore()
  const dialogs = useDialogsStore()
  const app = useAppStore()
  const {save} = useKeyboardRating()
  let request = 0

  function current() {
    return player.playlist[player.nowPlaying] ?? player.media
  }

  function isBlocked(): boolean {
    return app.isLocked
      || dialogs.mediaEditing.show
      || dialogs.markAdding.show
      || dialogs.confirm.show
  }

  async function setRating(rating: number): Promise<void> {
    const id = Number(current()?.id) || 0
    if (id <= 0 || isBlocked()) return
    const version = ++request
    const saved = await save([id], rating)
    if (!saved || version !== request) return
    if (!player.active || Number(current()?.id) !== id) return
    player.changePlayerStatusText({
      text: keyboardRatingText(rating),
      icon: rating === 0 ? 'star-outline' : 'star',
      color: rating === 0 ? null : '#fbc02d',
    })
  }

  return {setRating}
}
