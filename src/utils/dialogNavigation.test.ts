import {describe, expect, it, vi} from 'vitest'
import {ref, watch} from 'vue'
import {navigateAfterDialogClose} from './dialogNavigation'

describe('navigateAfterDialogClose', () => {
  it('navigates after the dialog update without waiting for a transition event', async () => {
    const dialog = ref(true)
    const events: string[] = []
    const stop = watch(dialog, () => events.push('closed'), {flush: 'post'})
    const navigate = vi.fn(() => events.push('navigate'))

    const pending = navigateAfterDialogClose(dialog, navigate)
    expect(dialog.value).toBe(false)
    expect(navigate).not.toHaveBeenCalled()
    await pending

    expect(events).toEqual(['closed', 'navigate'])
    expect(navigate).toHaveBeenCalledOnce()
    stop()
  })
})
