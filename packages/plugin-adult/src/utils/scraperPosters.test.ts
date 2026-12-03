import { describe, expect, it } from 'vitest'
import {
  assignmentsFromPosterUrls,
  assignScraperImageSlot,
  getOrderedScraperPosters,
  getPerformerScraperPosters,
  nextFreeScraperImageSlot,
  normalizeScraperPoster,
  pickPrimaryScraperPoster,
  toggleScraperImageAssignment,
} from './scraperPosters'
import type { ScraperPoster } from '../types/scraper'

const posters: ScraperPoster[] = [
  { id: 1, url: 'https://example.com/first.jpg', size: 10 },
  { id: 2, url: 'https://example.com/second.jpg', size: 200 },
  { id: 3, url: '', size: 300 },
]

describe('scraperPosters', () => {
  it('falls back to the profile image when a performer has no posters', () => {
    expect(getPerformerScraperPosters({posters: [], image: ' https://example.com/profile.jpg '})
      .map((item) => item.url)).toEqual(['https://example.com/profile.jpg'])
  })

  it('adds the profile image after the posters once', () => {
    expect(getPerformerScraperPosters({
      posters: [{url: 'https://example.com/a.jpg'}, {url: 'https://example.com/profile.jpg'}],
      image: 'https://example.com/profile.jpg',
    }).map((item) => item.url)).toEqual(['https://example.com/a.jpg', 'https://example.com/profile.jpg'])
  })

  it('returns nothing for a performer without pictures', () => {
    expect(getPerformerScraperPosters({posters: undefined, image: null})).toEqual([])
    expect(getPerformerScraperPosters(null)).toEqual([])
  })

  it('drops posters with a repeated url', () => {
    const result = getOrderedScraperPosters([
      { id: 'a', url: 'https://example.com/a.jpg', size: 0 },
      { id: 'b', url: 'https://example.com/a.jpg', size: 0 },
      { id: 'c', url: 'https://example.com/c.jpg', size: 0 },
    ])
    expect(result.map((item) => item.url)).toEqual([
      'https://example.com/a.jpg',
      'https://example.com/c.jpg',
    ])
  })

  it('keeps API order and skips posters without urls', () => {
    expect(getOrderedScraperPosters(posters).map((poster) => poster.id)).toEqual([1, 2])
  })

  it('picks the first poster in list order, not the largest', () => {
    expect(pickPrimaryScraperPoster(posters)?.id).toBe(1)
  })

  it('normalizes width, height, and size from raw API objects', () => {
    expect(
      normalizeScraperPoster({
        id: 'p1',
        url: 'https://example.com/a.jpg',
        size: '2048',
        width: '800',
        height: '1200',
      }),
    ).toEqual({
      id: 'p1',
      url: 'https://example.com/a.jpg',
      size: 2048,
      width: 800,
      height: 1200,
    })
  })

  it('drops invalid dimensions and empty urls during normalize', () => {
    expect(normalizeScraperPoster({url: '', size: 10})).toBeNull()
    expect(
      normalizeScraperPoster({
        url: 'https://example.com/b.jpg',
        width: 0,
        height: -1,
        size: 'nope',
      }),
    ).toEqual({
      id: 0,
      url: 'https://example.com/b.jpg',
      size: 0,
    })
  })

  it('auto-assigns slots in default order and clears on toggle', () => {
    let assignments = toggleScraperImageAssignment([], 'https://a.jpg')
    expect(assignments).toEqual([{url: 'https://a.jpg', type: 'main'}])

    assignments = toggleScraperImageAssignment(assignments, 'https://b.jpg')
    expect(assignments.map((item) => item.type)).toEqual(['main', 'avatar'])

    assignments = toggleScraperImageAssignment(assignments, 'https://a.jpg')
    expect(assignments).toEqual([{url: 'https://b.jpg', type: 'avatar'}])
  })

  it('stops assigning when all slots are taken', () => {
    const urls = ['a', 'b', 'c', 'd'].map((id) => `https://${id}.jpg`)
    let assignments = assignmentsFromPosterUrls(urls)
    expect(assignments).toHaveLength(3)
    expect(nextFreeScraperImageSlot(assignments)).toBeNull()

    const before = [...assignments]
    assignments = toggleScraperImageAssignment(assignments, 'https://g.jpg')
    expect(assignments).toEqual(before)
  })

  it('reassigns a url to another slot and frees the previous occupant', () => {
    const assignments = assignScraperImageSlot(
      [
        {url: 'https://a.jpg', type: 'main'},
        {url: 'https://b.jpg', type: 'avatar'},
      ],
      'https://b.jpg',
      'main',
    )
    expect(assignments).toEqual([{url: 'https://b.jpg', type: 'main'}])
  })

  it('maps ordered urls into the first N default slots', () => {
    expect(
      assignmentsFromPosterUrls(
        ['https://a.jpg', '', 'https://b.jpg', 'https://c.jpg'],
        4,
      ),
    ).toEqual([
      {url: 'https://a.jpg', type: 'main'},
      {url: 'https://b.jpg', type: 'avatar'},
      {url: 'https://c.jpg', type: 'header'},
    ])
  })
})
