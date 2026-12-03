import {beforeEach, expect, it, vi} from 'vitest'
import axios from 'axios'
import {parseOpenverseImage, plainText, searchOpenverse, importOpenversePhoto, wikimediaThumbnail} from './openverse'
import {downloadRemoteThumbnail} from './remoteThumbnailDownload'
import {addTagPhoto} from './tagPhotos'
import type {ApiDb} from '../types/db'
vi.mock('axios', () => ({default: {get: vi.fn()}}))
vi.mock('./remoteThumbnailDownload', () => ({downloadRemoteThumbnail: vi.fn()}))
vi.mock('./tagPhotos', () => ({addTagPhoto: vi.fn(), TagPhotoError: class extends Error {}}))
const record = {
  id: '12345678-1234-1234-1234-123456789abc', title: 'Forest', creator: 'Alice',
  creator_url: 'https://example.org/alice', foreign_landing_url: 'https://example.org/photo',
  thumbnail: 'https://example.org/thumb.jpg', url: 'https://example.org/original.jpg',
  license: 'by', license_version: '4.0', license_url: 'https://creativecommons.org/licenses/by/4.0/',
  attribution: 'Forest by Alice, CC BY 4.0',
}
beforeEach(() => vi.clearAllMocks())
it('preserves author, source and license, rejecting non-editable licenses and unsafe links', () => {
  expect(parseOpenverseImage(record)?.attribution).toMatchObject({creator: 'Alice', license: 'CC BY 4.0', sourceUrl: record.foreign_landing_url})
  expect(parseOpenverseImage({...record, license: 'by-nd'})).toBeNull()
  expect(parseOpenverseImage({...record, license_url: 'javascript:alert(1)'})).toBeNull()
})
it('searches with licenses allowing cropping and bounded requests', async () => {
  vi.mocked(axios.get).mockResolvedValue({data: {results: [record, {...record, license: 'by-nc-nd'}], page_count: 2}})
  const result = await searchOpenverse('forest', 2)
  expect(result.results).toHaveLength(1)
  expect(result.hasNext).toBe(false)
  expect(axios.get).toHaveBeenCalledWith(expect.stringContaining('api.openverse.org'), expect.objectContaining({params: expect.objectContaining({q: 'forest', page: 2, license: 'cc0,pdm,by,by-sa'}), maxRedirects: 0}))
})
it('retrieves authoritative metadata before safely downloading and saving the photo', async () => {
  vi.mocked(axios.get).mockResolvedValue({data: record})
  vi.mocked(downloadRemoteThumbnail).mockResolvedValue(Buffer.from('image'))
  await importOpenversePhoto({} as ApiDb, 7, record.id)
  expect(downloadRemoteThumbnail).toHaveBeenCalledWith(record.url, undefined, expect.objectContaining({'User-Agent': expect.stringContaining('MediaChips')}))
  expect(addTagPhoto).toHaveBeenCalledWith({}, 7, expect.objectContaining({image: Buffer.from('image').toString('base64'), attribution: expect.objectContaining({identifier: record.id, creator: 'Alice'})}))
})
it('rejects invalid ids and unsupported licenses without downloading', async () => {
  await expect(importOpenversePhoto({} as ApiDb, 7, '../other')).rejects.toThrow()
  expect(axios.get).not.toHaveBeenCalled()
  vi.mocked(axios.get).mockResolvedValue({data: {...record, license: 'by-nd'}})
  await expect(importOpenversePhoto({} as ApiDb, 7, record.id)).rejects.toThrow()
  expect(downloadRemoteThumbnail).not.toHaveBeenCalled()
})

it('uses Openverse page_count for pagination even though the API has no next URL', async () => {
  vi.mocked(axios.get).mockResolvedValue({data: {results: [record], page_count: 100}})
  expect((await searchOpenverse('forest', 1)).hasNext).toBe(true)
  expect((await searchOpenverse('forest', 20)).hasNext).toBe(false)
})

it('falls back to the Openverse preview when the source no longer serves the original', async () => {
  vi.mocked(axios.get).mockResolvedValue({data: record})
  vi.mocked(downloadRemoteThumbnail)
    .mockRejectedValueOnce(new Error('Request failed with status code 502'))
    .mockResolvedValueOnce(Buffer.from('preview'))
  await importOpenversePhoto({} as ApiDb, 7, record.id)
  expect(downloadRemoteThumbnail).toHaveBeenLastCalledWith(record.thumbnail, undefined, expect.any(Object))
  expect(addTagPhoto).toHaveBeenCalledWith({}, 7, expect.objectContaining({image: Buffer.from('preview').toString('base64')}))
})
it('fails with a plain error when neither the original nor the preview can be downloaded', async () => {
  vi.mocked(axios.get).mockResolvedValue({data: record})
  vi.mocked(downloadRemoteThumbnail).mockRejectedValue(new Error('403'))
  await expect(importOpenversePhoto({} as ApiDb, 7, record.id)).rejects.toThrow('no longer available')
  expect(addTagPhoto).not.toHaveBeenCalled()
})
it('strips HTML from titles and credits', () => {
  expect(plainText("<div class='fn'> Post Medieval  Toy</div>", 500)).toBe('Post Medieval Toy')
  expect(plainText('Tom &amp; Jerry', 500)).toBe('Tom & Jerry')
  expect(parseOpenverseImage({...record, title: '<b>Forest</b>', creator: '<a href="x">Alice</a>'})).toMatchObject({title: 'Forest', attribution: {creator: 'Alice'}})
})
it('derives a direct Wikimedia preview, used when Openverse cannot serve one', () => {
  expect(wikimediaThumbnail('https://upload.wikimedia.org/wikipedia/commons/e/e1/Toy.jpg'))
    .toBe('https://upload.wikimedia.org/wikipedia/commons/thumb/e/e1/Toy.jpg/500px-Toy.jpg')
  expect(wikimediaThumbnail('https://upload.wikimedia.org/wikipedia/commons/e/e1/Drawing.svg')).toBeNull()
  expect(wikimediaThumbnail('https://example.org/a.jpg')).toBeNull()
  expect(parseOpenverseImage(record)?.fallbackThumbnail).toBeNull()
})
