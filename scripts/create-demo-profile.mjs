#!/usr/bin/env node
/** Generate an isolated, synthetic library. Never reads an existing user profile. */
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {createRequire} from 'node:module'
import {fileURLToPath} from 'node:url'
import {spawnSync} from 'node:child_process'
import sharp from 'sharp'
import ffmpeg from 'ffmpeg-static'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const require = createRequire(import.meta.url)

export function landscapeSvg(index) {
  const palettes = [['#f6b68d', '#654c82', '#313d63'], ['#b2ded8', '#438e98', '#244854'], ['#e8cc9c', '#b57860', '#684a50'], ['#bccbe9', '#7985b5', '#414d81']]
  const [sky, far, near] = palettes[index % palettes.length]
  const peak = 130 + (index % 5) * 30
  return `<svg xmlns="http://www.w3.org/2000/svg" width="960" height="600"><rect width="960" height="600" fill="${sky}"/><circle cx="${160 + index % 7 * 90}" cy="130" r="62" fill="#fff4da"/><path d="M0 460L260 ${peak}L540 430L760 180L960 380V600H0Z" fill="${far}"/><path d="M0 490Q220 330 480 490T960 450V600H0Z" fill="${near}"/></svg>`
}

export async function createDemoProfile() {
  const {bootstrapDatabase} = require('../.backend-build/api/db/migrationRunner.js')
  const Database = require('better-sqlite3')
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-synthetic-demo-'))
  const library = path.join(profile, 'app_storage', 'demo')
  fs.mkdirSync(library, {recursive: true})
  fs.writeFileSync(path.join(profile, 'config.json'), JSON.stringify({
    port: 12339, allowLanAccess: '0', onboardingCompleted: '1', onboardingPaused: '0',
    lastSeenVersion: JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).version,
    proAccessSettled: '1', freeLibraryCapSettled: '1',
    databases: [{id: 'demo', name: 'Creative collection', active: true, createdAt: Date.now()}],
  }))
  await bootstrapDatabase(path.join(library, 'db.sqlite'))
  const db = new Database(path.join(library, 'db.sqlite'))
  try {
    const now = new Date().toISOString()
    for (const [option, value] of Object.entries({
      onboardingCompleted: '1', onboardingPaused: '0', locale: 'en', advancedUi: '1', allowLanAccess: '0',
      show_ip_at_home_screen: '0', startupHealthNotifications: '0', count_number_of_views: '0',
      open_player_in_separate_window: '0', isPlayVideoInSystemPlayer: '0',
      videoPreviewStatic: 'thumbnail', videoPreviewHover: 'none',
    })) db.prepare('INSERT INTO settings (option, value, createdAt, updatedAt) VALUES (?, ?, ?, ?) ON CONFLICT(option) DO UPDATE SET value = excluded.value').run(option, value, now, now)
    const meta = db.prepare("SELECT id FROM meta WHERE type = 'array' ORDER BY id LIMIT 1").get()
    const themes = ['Alpine escape', 'Coastal light', 'Desert dreams', 'Blue hour', 'Quiet morning', 'Open horizons']
    const tagIds = themes.map((name, i) => Number(db.prepare('INSERT INTO tags (name, metaId, color, createdAt, updatedAt) VALUES (?, ?, ?, ?, ?)').run(name, meta.id, ['#7985b5', '#438e98', '#b57860'][i % 3], now, now).lastInsertRowid))
    const types = db.prepare("SELECT id, type FROM mediaTypes WHERE type IN ('video', 'image')").all()
    for (const type of types) {
      const folder = type.type === 'video' ? 'videos' : 'images'
      for (const sub of ['originals', 'thumbs', 'grids']) fs.mkdirSync(path.join(library, 'media', folder, sub), {recursive: true})
      for (let i = 0; i < (type.type === 'video' ? 8 : 24); i++) {
        const name = `${themes[i % themes.length]} ${String(i + 1).padStart(2, '0')}`
        const image = await sharp(Buffer.from(landscapeSvg(i))).jpeg({quality: 85}).toBuffer()
        const ext = type.type === 'video' ? 'mp4' : 'jpg'
        const file = path.join(library, 'media', folder, 'originals', `${i + 1}.${ext}`)
        if (type.type === 'video') {
          const cover = path.join(library, 'media', folder, 'originals', `${i + 1}.jpg`)
          fs.writeFileSync(cover, image)
          const result = spawnSync(ffmpeg, ['-hide_banner', '-loglevel', 'error', '-loop', '1', '-i', cover, '-t', '6', '-vf', "scale=640:400,zoompan=z='min(zoom+0.001,1.1)':d=150:s=640x400:fps=25", '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', file])
          if (result.status !== 0) throw new Error(`ffmpeg failed: ${result.stderr}`)
        } else fs.writeFileSync(file, image)
        const id = Number(db.prepare('INSERT INTO media (path, basename, name, ext, filesize, mediaTypeId, rating, favorite, views, createdAt, updatedAt, mediaCreatedAt) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)').run(file, path.basename(file), name, ext, fs.statSync(file).size, type.id, i % 6, i % 4 === 0 ? 1 : 0, i * 3, now, now, now).lastInsertRowid)
        fs.writeFileSync(path.join(library, 'media', folder, 'thumbs', `${id}.jpg`), image)
        fs.writeFileSync(path.join(library, 'media', folder, 'grids', `${id}.jpg`), image)
        db.prepare('INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?, ?, ?)').run(id, tagIds[i % tagIds.length], meta.id)
        if (type.type === 'video') {
          db.prepare('INSERT INTO videoMetadata (mediaId, width, height, duration, fps, codec) VALUES (?, 640, 400, 6, 25, ?)').run(id, 'h264')
          db.prepare('INSERT INTO marks (type, text, time, mediaId) VALUES (?, ?, 2, ?)').run('bookmark', 'A moment worth keeping', id)
        } else db.prepare('INSERT INTO imageMetadata (mediaId, width, height) VALUES (?, 960, 600)').run(id)
      }
    }
    db.prepare('INSERT INTO playlists (name, favorite, createdAt, updatedAt) VALUES (?, 1, ?, ?)').run('Weekend inspiration', now, now)
    const playlist = db.prepare('SELECT id FROM playlists ORDER BY id DESC LIMIT 1').get()
    for (const {id} of db.prepare('SELECT id FROM media WHERE favorite = 1').all()) db.prepare('INSERT INTO mediaInPlaylists (mediaId, playlistId) VALUES (?, ?)').run(id, playlist.id)
  } finally {
    db.close()
  }
  return profile
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const prepared = spawnSync('node', ['scripts/run-server.mjs', '--prepare'], {cwd: root, stdio: 'inherit'})
  if (prepared.status !== 0) process.exit(prepared.status ?? 1)
  const profile = await createDemoProfile()
  if (process.argv.includes('--record')) {
    try {
      const recorded = spawnSync('node', ['scripts/record-demo-fixtures.mjs', '--profile', profile], {cwd: root, stdio: 'inherit'})
      process.exitCode = recorded.status ?? 1
    } finally {
      fs.rmSync(profile, {recursive: true, force: true})
    }
  } else console.log(`Demo profile: ${profile}`)
}
