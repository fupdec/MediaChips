import {expect, it, vi} from 'vitest'
import {takePastedImages} from './pastedImages'

function paste(files: File[], defaultPrevented = false) {
  return {clipboardData: {files}, defaultPrevented, preventDefault: vi.fn()} as unknown as ClipboardEvent
}

it('takes clipboard images while ignoring other files', () => {
  const image = new File(['photo'], 'photo.png', {type: 'image/png'})
  const event = paste([new File(['text'], 'note.txt', {type: 'text/plain'}), image])
  expect(takePastedImages(event)).toEqual([image])
  expect(event.preventDefault).toHaveBeenCalledOnce()
})

it('preserves normal text pastes and does not import images twice', () => {
  const text = paste([])
  expect(takePastedImages(text)).toEqual([])
  expect(text.preventDefault).not.toHaveBeenCalled()
  const handled = paste([new File(['photo'], 'photo.png', {type: 'image/png'})], true)
  expect(takePastedImages(handled)).toEqual([])
  expect(handled.preventDefault).not.toHaveBeenCalled()
})
