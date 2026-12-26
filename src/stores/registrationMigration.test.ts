import {beforeEach, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'

const mocks = vi.hoisted(() => ({
  app: {config: {registration: ''} as {registration: string; locked?: boolean}},
  settings: {registration: ''},
  updateConfig: vi.fn(),
  setOption: vi.fn(),
}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.app}))
vi.mock('@/stores/settings', () => ({default: () => mocks.settings}))
vi.mock('@/services/configService', () => ({updateConfig: mocks.updateConfig, refreshServerConfig: vi.fn()}))
vi.mock('@/services/settingsService', () => ({setOption: mocks.setOption}))
import {useRegistrationStore} from './registration'

const legacy = JSON.stringify({license_code: 'legacy-key', license_expiry: '0000-00-00', fingerprint_1: 'device'})
beforeEach(() => {
  setActivePinia(createPinia())
  vi.resetAllMocks()
  mocks.app.config = {registration: ''}
  mocks.settings.registration = legacy
})

it.each(['', 'invalid-config-value', '{"license_expiry":"2099-01-01"}', 'null', '[]'])(
  'migrates valid legacy data when config is unusable: %s', async (registration) => {
    mocks.app.config.registration = registration
    await useRegistrationStore().migrateRegistrationFromDbIfNeeded()
    expect(mocks.updateConfig).toHaveBeenCalledWith({registration: legacy})
    expect(mocks.app.config.registration).toBe(legacy)
    expect(mocks.settings.registration).toBe(legacy)
    expect(mocks.setOption).not.toHaveBeenCalled()
  },
)

it('preserves conflicting legacy data without replacing an existing valid key', async () => {
  mocks.app.config.registration = JSON.stringify({license_code: 'other-key', license_expiry: '2099-01-01'})
  await useRegistrationStore().migrateRegistrationFromDbIfNeeded()
  expect(mocks.updateConfig).not.toHaveBeenCalled()
  expect(mocks.settings.registration).toBe(legacy)
  expect(mocks.setOption).not.toHaveBeenCalled()
})

it('does not take a license hidden until login for a missing one', async () => {
  mocks.app.config = {registration: '', locked: true}
  await useRegistrationStore().migrateRegistrationFromDbIfNeeded()
  expect(mocks.updateConfig).not.toHaveBeenCalled()
})

it('keeps legacy data if persisting the migration fails', async () => {
  mocks.updateConfig.mockRejectedValueOnce(new Error('disk full'))
  await expect(useRegistrationStore().migrateRegistrationFromDbIfNeeded()).rejects.toThrow('disk full')
  expect(mocks.app.config.registration).toBe('')
  expect(mocks.settings.registration).toBe(legacy)
})

it('does not migrate malformed legacy data', async () => {
  mocks.settings.registration = 'invalid-legacy-value'
  await useRegistrationStore().migrateRegistrationFromDbIfNeeded()
  expect(mocks.updateConfig).not.toHaveBeenCalled()
  expect(mocks.settings.registration).toBe('invalid-legacy-value')
})

it('retains the legacy recovery copy when refreshing license information', async () => {
  await useRegistrationStore().updateRegInfo({license_code: 'other-key', license_expiry: '2099-01-01'})
  expect(mocks.settings.registration).toBe(legacy)
  expect(mocks.setOption).not.toHaveBeenCalled()
})

it('recognizes a lifetime license only for a matching device', () => {
  mocks.app.config.registration = legacy
  const store = useRegistrationStore()
  store.machineId = 'device'
  expect(store.reg).toBe(true)
  store.machineId = 'other'
  expect(store.reg).toBe(false)
})

it('does not repeat a successful migration on the next startup', async () => {
  const store = useRegistrationStore()
  await store.migrateRegistrationFromDbIfNeeded()
  await store.migrateRegistrationFromDbIfNeeded()
  expect(mocks.updateConfig).toHaveBeenCalledTimes(1)
  expect(mocks.settings.registration).toBe(legacy)
})
