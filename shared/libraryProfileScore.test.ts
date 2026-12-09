import {describe, expect, it} from 'vitest'
import {
  PROFILE_SUGGEST_THRESHOLD,
  pickSuggestedProfile,
  scoreLibraryProfile,
  type LibraryProfileSignalInput,
} from './libraryProfileScore'

function base(partial: Partial<LibraryProfileSignalInput> = {}): LibraryProfileSignalInput {
  return {
    paths: [],
    typeMix: {video: 0, image: 0, audio: 0, text: 0},
    adultUiAvailable: true,
    ...partial,
  }
}

describe('scoreLibraryProfile', () => {
  it('boosts adult strongly for stash sourceHint', () => {
    const result = scoreLibraryProfile(base({
      sourceHint: 'stash',
      typeMix: {video: 10, image: 0, audio: 0, text: 0},
      paths: ['/library/scenes/a.mp4'],
    }))
    expect(result.scores.adult).toBeGreaterThanOrEqual(PROFILE_SUGGEST_THRESHOLD)
    expect(result.suggested).toBe('adult')
    expect(result.reasons).toContain('source_stash')
  })

  it('suggests photos for image-heavy dumps', () => {
    const result = scoreLibraryProfile(base({
      typeMix: {video: 2, image: 40, audio: 0, text: 0},
      paths: ['/Users/me/Pictures/vacation/IMG_001.jpg', '/Users/me/DCIM/100CANON/img.jpg'],
    }))
    expect(result.suggested).toBe('photos')
    expect(result.reasons).toContain('image_heavy')
  })

  it('suggests movies for year + movie-like folders', () => {
    const result = scoreLibraryProfile(base({
      typeMix: {video: 20, image: 1, audio: 0, text: 0},
      paths: [
        '/Movies/Inception (2010)/Inception.2010.1080p.BluRay.mkv',
        '/Movies/Dune (2021)/Dune.2021.2160p.mkv',
        '/Films/The Matrix (1999)/matrix.mkv',
      ],
    }))
    expect(result.suggested).toBe('movies')
    expect(result.reasons).toEqual(expect.arrayContaining(['year_folder_layout', 'video_heavy']))
  })

  it('leans adult on curated path tokens even without stash', () => {
    const result = scoreLibraryProfile(base({
      typeMix: {video: 15, image: 0, audio: 0, text: 0},
      paths: [
        '/media/stash/performers/Jane/scene1.mp4',
        '/media/onlyfans/creator/clip.mp4',
        '/downloads/xxx/site_scene.mp4',
      ],
    }))
    expect(result.scores.adult).toBeGreaterThan(result.scores.movies)
    expect(result.suggested).toBe('adult')
    expect(result.reasons).toContain('path_adult_tokens')
  })

  it('biases jellyfin/plex/emby toward movies, not adult', () => {
    const result = scoreLibraryProfile(base({
      sourceHint: 'jellyfin',
      typeMix: {video: 12, image: 0, audio: 0, text: 0},
      paths: ['/data/media/show.mkv'],
    }))
    expect(result.scores.movies).toBeGreaterThan(result.scores.adult)
    expect(result.reasons).toContain('source_media_server')
  })

  it('returns null suggested for empty or ambiguous libraries', () => {
    const empty = scoreLibraryProfile(base())
    expect(empty.suggested).toBeNull()
    expect(empty.scores.adult).toBe(0)
    expect(empty.scores.movies).toBe(0)
    expect(empty.scores.photos).toBe(0)

    const mixed = scoreLibraryProfile(base({
      typeMix: {video: 5, image: 5, audio: 2, text: 0},
      paths: ['/misc/file1.bin', '/misc/file2.bin'],
    }))
    expect(mixed.suggested).toBeNull()
  })
})

describe('pickSuggestedProfile', () => {
  it('returns null below threshold and the winner above it', () => {
    expect(pickSuggestedProfile({adult: 0.2, movies: 0.3, photos: 0.1})).toBeNull()
    expect(pickSuggestedProfile({adult: 0.2, movies: 0.5, photos: 0.1})).toBe('movies')
  })
})
