import {afterEach, describe, expect, it, vi} from 'vitest'
import {collectNativeBlurRegions} from './nativeVideoBlur'

function surface(parent: HTMLElement, blur: string, rect = {left: 10, top: 20, width: 80, height: 30}) {
  const el = document.createElement('div')
  parent.append(el)
  el.style.backdropFilter = blur
  el.style.borderTopLeftRadius = '20px'
  vi.spyOn(el, 'getClientRects').mockReturnValue([rect] as unknown as DOMRectList)
  vi.spyOn(el, 'getBoundingClientRect').mockReturnValue(rect as DOMRect)
  return el
}

afterEach(() => { document.body.replaceChildren(); vi.restoreAllMocks() })

describe('native video blur regions', () => {
  it('uses viewport coordinates and clamps rounded corners to the surface', () => {
    surface(document.body, 'blur(10px)')
    expect(collectNativeBlurRegions(document.body)).toEqual([{x: 10, y: 20, w: 80, h: 30, r: 15}])
  })

  it('does not blur unfiltered, disabled or hidden surfaces', () => {
    surface(document.body, 'none')
    surface(document.body, 'blur(0px)')
    surface(document.body, 'blur(0)')
    surface(document.body, 'blur(10px)').style.visibility = 'hidden'
    surface(document.body, 'blur(10px)').style.opacity = '0'
    const hidden = surface(document.body, 'blur(10px)')
    vi.mocked(hidden.getClientRects).mockReturnValue([] as unknown as DOMRectList)
    expect(collectNativeBlurRegions(document.body)).toEqual([])
  })

  it('keeps one region for a button group and separate regions for adjacent buttons', () => {
    const group = surface(document.body, 'blur(10px)')
    surface(group, 'blur(10px)')
    surface(document.body, 'blur(18px) saturate(1.35)')
    expect(collectNativeBlurRegions(document.body)).toHaveLength(2)
  })

  it('excludes surfaces hidden by an ancestor or a finished fade', () => {
    const el = surface(document.body, 'blur(10px)')
    Object.defineProperty(el, 'checkVisibility', {value: vi.fn(() => false)})
    expect(collectNativeBlurRegions(document.body)).toEqual([])
    expect(el.checkVisibility).toHaveBeenCalledWith({checkOpacity: true, checkVisibilityCSS: true})
  })

  it('bounds IPC payloads even for a large surface tree', () => {
    for (let i = 0; i < 270; i++) surface(document.body, 'blur(10px)')
    expect(collectNativeBlurRegions(document.body)).toHaveLength(256)
  })
})
