#!/usr/bin/env node
/** Run against `npm run demo:preview`; no backend should be running. */
import assert from 'node:assert/strict'
import {chromium} from '@playwright/test'

const base = process.env.DEMO_URL || 'http://127.0.0.1:4173'
const browser = await chromium.launch({headless: true})
try {
  const context = await browser.newContext({viewport: {width: 1440, height: 900}})
  const errors = []
  const external = []
  const page = await context.newPage()
  page.on('pageerror', error => errors.push(error.message))
  page.on('request', request => {
    if (new URL(request.url()).origin !== new URL(base).origin) external.push(request.url())
  })
  await page.goto(base, {waitUntil: 'networkidle'})
  await page.locator('.demo-badge').waitFor()
  await page.goto(`${base}/media?mediaTypeId=1`, {waitUntil: 'networkidle'})
  assert.equal(await page.locator('.item').count(), 8)
  await page.locator('.item .item_preview').first().click({position: {x: 40, y: 30}})
  await page.waitForFunction(() => [...document.querySelectorAll('video')].some(video => video.readyState >= 3 && video.currentTime > 0))
  await page.goto(`${base}/media?mediaTypeId=2`, {waitUntil: 'networkidle'})
  assert.equal(await page.locator('.item').count(), 24)
  const hint = page.getByRole('button', {name: 'Got it', exact: true})
  if (await hint.isVisible()) await hint.click()
  await page.locator('.item .item_preview').first().click({position: {x: 40, y: 30}})
  await page.waitForTimeout(500)
  assert.equal(await page.getByText('Not available in the demo', {exact: true}).count(), 0)
  assert.deepEqual(errors, [], 'Demo emitted uncaught browser errors')
  assert.deepEqual(external, [], 'Demo tried to reach another origin')
  console.log('Demo smoke passed: home, 8 videos, playback, 24 images; no browser errors or external requests.')
} finally {
  await browser.close()
}
