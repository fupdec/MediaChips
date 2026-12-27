import { describe, expect, it, vi, beforeEach } from 'vitest'

vi.mock('axios', () => ({
  default: {
    get: vi.fn(),
  },
}))

import axios from 'axios'
import { downloadRemoteImage } from './remoteImageDownload'
import { publicHttpAgent, publicHttpsAgent } from './webVideo/network'

function jpegBytes(fill = 1) {
  const buffer = Buffer.alloc(256, fill)
  buffer[0] = 0xff
  buffer[1] = 0xd8
  buffer[2] = 0xff
  return buffer
}

describe('downloadRemoteImage', () => {
  beforeEach(() => {
    vi.mocked(axios.get).mockReset()
  })

  it('returns downloaded image bytes for valid responses', async () => {
    vi.mocked(axios.get).mockResolvedValue({
      status: 200,
      data: jpegBytes(1),
      headers: {'content-type': 'image/jpeg'},
    })

    const buffer = await downloadRemoteImage('https://cdn.example.com/poster.jpg', {retries: 1})
    expect(buffer.length).toBe(256)
  })

  it('retries when the first download attempt fails', async () => {
    vi.mocked(axios.get)
      .mockRejectedValueOnce(new Error('network'))
      .mockRejectedValueOnce(new Error('network'))
      .mockResolvedValue({
        status: 200,
        data: jpegBytes(2),
        headers: {'content-type': 'image/jpeg'},
      })

    const buffer = await downloadRemoteImage('https://cdn.example.com/poster.jpg', {retries: 2})
    expect(buffer.length).toBe(256)
    expect(axios.get).toHaveBeenCalled()
  })

  it('rejects unsupported content types', async () => {
    vi.mocked(axios.get).mockResolvedValue({
      status: 200,
      data: Buffer.alloc(256, 3),
      headers: {'content-type': 'text/html'},
    })

    await expect(
      downloadRemoteImage('https://cdn.example.com/poster.jpg', {retries: 1}),
    ).rejects.toThrow('Unexpected content type')
  })

  it('prefers theporndb.net referer for TPDB CDN URLs', async () => {
    vi.mocked(axios.get).mockResolvedValue({
      status: 200,
      data: jpegBytes(4),
      headers: {'content-type': 'image/jpeg'},
    })

    await downloadRemoteImage(
      'https://cdn.theporndb.net/scene/aa/bb/cc/hash/background/poster.webp',
      {retries: 1},
    )

    expect(axios.get).toHaveBeenCalledWith(
      'https://cdn.theporndb.net/scene/aa/bb/cc/hash/background/poster.webp',
      expect.objectContaining({
        headers: expect.objectContaining({
          Referer: 'https://theporndb.net/',
        }),
      }),
    )
  })

  it.each([
    'http://127.0.0.1/admin.png',
    'http://169.254.169.254/latest/meta-data/',
    'http://192.168.1.1/router.png',
    'http://[::1]/x.png',
    'http://localhost:12321/api/get-file?url=/etc/passwd',
    'http://nas.local/photo.jpg',
    'http://router/photo.jpg',
    'https://user:pass@cdn.example.com/a.jpg',
    'file:///etc/passwd',
    'ftp://cdn.example.com/a.jpg',
  ])('refuses %s without making a request', async (url) => {
    await expect(downloadRemoteImage(url, {retries: 1})).rejects.toThrow(/image url/i)
    expect(axios.get).not.toHaveBeenCalled()
  })

  it('downloads through the DNS-checking agents with env proxies and auto-redirects off', async () => {
    vi.mocked(axios.get).mockResolvedValue({
      status: 200,
      data: jpegBytes(5),
      headers: {'content-type': 'image/png'},
    })

    await downloadRemoteImage('https://cdn.example.com/a.png', {retries: 1})

    const options = vi.mocked(axios.get).mock.calls[0][1] as Record<string, unknown>
    expect(options).toMatchObject({proxy: false, maxRedirects: 0})
    expect(options.httpAgent).toBe(publicHttpAgent)
    expect(options.httpsAgent).toBe(publicHttpsAgent)
  })

  it('follows a redirect to another public host', async () => {
    vi.mocked(axios.get)
      .mockResolvedValueOnce({status: 302, data: Buffer.alloc(0), headers: {location: 'https://img.example.org/b.jpg'}})
      .mockResolvedValueOnce({status: 200, data: jpegBytes(6), headers: {'content-type': 'image/jpeg'}})

    const buffer = await downloadRemoteImage('https://cdn.example.com/a.jpg', {retries: 1})
    expect(buffer.length).toBe(256)
    expect(vi.mocked(axios.get).mock.calls[1][0]).toBe('https://img.example.org/b.jpg')
  })

  it('refuses a redirect into the private network', async () => {
    vi.mocked(axios.get).mockResolvedValue({
      status: 302,
      data: Buffer.alloc(0),
      headers: {location: 'http://169.254.169.254/latest/meta-data/'},
    })

    await expect(downloadRemoteImage('https://cdn.example.com/a.jpg', {retries: 1}))
      .rejects.toThrow(/public web address|image url/i)
    expect(vi.mocked(axios.get).mock.calls.every(([url]) => !String(url).includes('169.254'))).toBe(true)
  })
})

