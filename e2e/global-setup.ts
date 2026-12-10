import type {FullConfig} from '@playwright/test'
import {FEATURE_HINTS} from '../src/services/featureHints'

async function putSetting(baseURL: string, option: string, value: string) {
  const response = await fetch(new URL(`/api/Setting/${option}`, baseURL), {
    method: 'PUT',
    headers: {'content-type': 'application/json'},
    body: JSON.stringify({value}),
  })
  if (!response.ok) {
    throw new Error(`Could not set ${option} for E2E: ${response.status}`)
  }
}

async function updateConfig(baseURL: string, partial: Record<string, unknown>) {
  const response = await fetch(new URL('/api/update-config', baseURL), {
    method: 'POST',
    headers: {'content-type': 'application/json'},
    body: JSON.stringify(partial),
  })
  if (!response.ok) {
    throw new Error(`Could not update config for E2E: ${response.status}`)
  }
}

export default async function globalSetup(config: FullConfig) {
  const baseURL = config.projects[0]?.use.baseURL
  if (!baseURL) throw new Error('E2E baseURL is not configured')
  // Specs cover the full interface (all settings sections, tag categories,
  // condition filters). Force "Advanced features" on for the isolated E2E
  // profile so a local default flip cannot hide those surfaces.
  await putSetting(baseURL, 'advancedUi', '1')
  // First successful import would otherwise open the persistent library-profile
  // chooser on top of the adding-process dialog and break Retry/Stop assertions.
  await putSetting(baseURL, 'libraryProfileSuggestion', 'dismissed')
  // Mark every coachmark seen once for the whole run. Per-test page.route mocks of
  // /api/config race with Playwright 1.61 ("Route is already handled") under load.
  await updateConfig(baseURL, {
    seenFeatureHints: FEATURE_HINTS.map(hint => hint.id).join(','),
  })
}
