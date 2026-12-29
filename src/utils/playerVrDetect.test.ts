import {describe, expect, it} from 'vitest'
import {automaticVrMode, detectVrModeFromName} from './playerVrDetect'

describe('detectVrModeFromName', () => {
  it.each([
    ['Beach_8K_180_LR', '180-sbs'],
    ['studio-title-180_180x180_3dh_LR', '180-sbs'],
    ['Title_original_3840p_12345_LR_180', '180-sbs'],
    ['Title.180.SBS', '180-sbs'],
    ['Title 180_8K_TB', '180-tb'],
    ['Title_360_TB', '360-tb'],
    ['Title_360_OU', '360-tb'],
    ['Title_360_mono', '360-mono'],
    ['Title_360x180', '360-mono'],
    ['Title_360x180_3dv', '360-tb'],
    ['Title_VR180', '180-sbs'],
    ['Title_vr360', '360-mono'],
    ['Title 180lr', '180-sbs'],
    ['Title SBS180', '180-sbs'],
    ['VR 360 tour of the city', '360-mono'],
    ['VR title SBS', '180-sbs'],
    ['Видео_180_LR', '180-sbs'],
  ])('%s -> %s', (name, mode) => {
    expect(detectVrModeFromName(name)).toBe(mode)
  })

  it.each([
    '180226_0803_1080P_4000K',
    '6338d1_360_800_Title',
    '80415vrd1_1080_8000_Title',
    'site.e180.title',
    'title-(hls-360p-ae942)',
    'sbsides.19.01.17',
    'Xbox 360 review',
    'Поворот на 180 градусов',
    'Title 180',
    'Movie 3D SBS 1080p',
    'Rester ou partir en 24 heures avec 360 euros',
    'Title_VR',
    'Title_MKX200_LR_180',
    'Title_FISHEYE190_LR',
    '',
  ])('leaves "%s" flat', name => {
    expect(detectVrModeFromName(name)).toBeNull()
  })

  it('trusts a bare VR mark only with the frame of a VR video', () => {
    expect(detectVrModeFromName('StudioVR - Title', {width: 5760, height: 2880})).toBe('180-sbs')
    expect(detectVrModeFromName('StudioVR - Title', {width: 1920, height: 1080})).toBeNull()
    expect(detectVrModeFromName('Title', {width: 3840, height: 1920})).toBeNull()
  })
})

describe('automaticVrMode', () => {
  it('prefers the file metadata of this very video to its name', () => {
    const media = {id: 5, path: '/videos/Title_180_LR.mp4'}
    expect(automaticVrMode(media, null)).toBe('180-sbs')
    expect(automaticVrMode(media, {id: 5, mode: '360-tb'})).toBe('360-tb')
    expect(automaticVrMode(media, {id: 6, mode: '360-tb'})).toBe('180-sbs')
  })

  it('reads encoded remote paths, the card name, and ignores folders', () => {
    expect(automaticVrMode({id: 5, path: 'nas://id/Some%20Title%20180%20LR.mp4'}, null)).toBe('180-sbs')
    expect(automaticVrMode({id: 5, path: 'C:\\v\\a.mp4', name: 'Title 360 TB'}, null)).toBe('360-tb')
    expect(automaticVrMode({id: 5, path: '/VR 180 LR/a 100%.mp4', name: 'a'}, null)).toBe('off')
    expect(automaticVrMode(null, null)).toBe('off')
  })
})
