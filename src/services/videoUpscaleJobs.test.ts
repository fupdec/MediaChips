import {beforeEach, describe, expect, it, vi} from 'vitest'
import type {VideoUpscaleJobResponse} from '@shared/api/payloads'

const mocks = vi.hoisted(() => ({
  tasks: {setTask: vi.fn(() => 'task-1'), updateTask: vi.fn(), removeTask: vi.fn()},
  app: {dbPath: 'lib'},
  dialogs: {openVideoUpscaleJob: vi.fn()},
  api: {getUpscaleJob: vi.fn(), cancelUpscale: vi.fn(), listUpscaleJobs: vi.fn()},
  notify: vi.fn(),
}))
vi.mock('@/stores/tasks', () => ({useTasksStore: () => mocks.tasks}))
vi.mock('@/stores/app', () => ({useAppStore: () => mocks.app}))
vi.mock('@/stores/dialogs', () => ({useDialogsStore: () => mocks.dialogs}))
vi.mock('@/services/typedApi/tasks', () => ({tasksApi: mocks.api}))
vi.mock('@/services/notificationService', () => ({setNotification: mocks.notify}))
vi.mock('@/services/electronBridge', () => ({isElectron: () => false}))
vi.mock('@/services/shellService', () => ({openPath: vi.fn()}))
vi.mock('@/composable/mediaAddedSync', () => ({notifyMediaAdded: vi.fn()}))
vi.mock('@/i18n/loadLocale', () => ({i18n: {global: {t: (key: string, params: Record<string, unknown> = {}) =>
  Object.keys(params).length ? `${key}(${Object.values(params).join(',')})` : key}}}))

const {
  formatPreviewLength, formatUpscaleEta, isUpscaleEntryFinalizing, isUpscaleTaskFollowedHere, trackUpscaleJob, upscaleEntryText, upscaleJobProgress, upscaleJobs, upscaleTaskView,
} = await import('./videoUpscaleJobs')

type Job = VideoUpscaleJobResponse
const t = (key: string, params: Record<string, unknown> = {}) => Object.keys(params).length ? `${key}(${Object.values(params).join(',')})` : key
const entry = (patch: Partial<Job['items'][number]> = {}): Job['items'][number] => ({id: 1, path: '/v/tape.avi', status: 'queued', progress: 0, ...patch})
const job = (patch: Partial<Job> = {}): Job => ({id: 'j1', status: 'running', createdAt: 0, items: [entry()], ...patch})

beforeEach(() => {
  vi.clearAllMocks()
  upscaleJobs.clear()
})

describe('upscaleJobProgress', () => {
  it('shows the engine download percentage while the engine downloads', () => {
    expect(upscaleJobProgress(job({items: [entry({status: 'downloading', downloadPercent: 42})]}))).toBe(42)
    expect(upscaleJobProgress(job({items: [entry({status: 'downloading'})]}))).toBeUndefined()
  })

  it('averages the videos and counts finished ones as complete', () => {
    expect(upscaleJobProgress(job({items: [entry({status: 'done', progress: 100}), entry({id: 2, status: 'running', progress: 50})]}))).toBe(75)
    expect(upscaleJobProgress(job({items: [entry({status: 'error'}), entry({id: 2, status: 'running', progress: 0})]}))).toBe(50)
  })

  it('is indeterminate before anything is measurable', () => {
    expect(upscaleJobProgress(job())).toBeUndefined()
  })
})

describe('upscaleTaskView', () => {
  it('names the trial length and offers to cancel the download', () => {
    const view = upscaleTaskView(job({preview: 5, items: [entry({status: 'downloading', downloadPercent: 10})]}), t)
    expect(view.title).toBe('video_upscale.task_preview(video_upscale.preview_seconds(5))')
    expect(view.subtitle).toBe('video_upscale.status_downloading · 10%')
    expect(view.actionLabel).toBe('video_upscale.cancel_download')
  })

  it('shows which video of a batch runs and the time left without frames so ETA stays visible', () => {
    const view = upscaleTaskView(job({items: [
      entry({status: 'done', progress: 100}),
      entry({id: 2, path: 'C:\\v\\b.mp4', status: 'running', progress: 10, framesDone: 5, framesTotal: 50, etaSeconds: 90}),
    ]}), t)
    expect(view.title).toBe('video_upscale.title')
    expect(view.subtitle).toBe('2 / 2 · video_upscale.status_running · video_upscale.eta(video_conversion.eta_minutes(1,30)) · b.mp4')
    expect(view.actionLabel).toBe('video_upscale.cancel')
  })

  it('switches to finalizing instead of showing frames past the estimate', () => {
    const over = entry({status: 'running', progress: 99, framesDone: 159, framesTotal: 150})
    expect(isUpscaleEntryFinalizing(over)).toBe(true)
    expect(upscaleEntryText(over, t)).toBe('video_upscale.status_encoding')
    expect(upscaleTaskView(job({items: [over]}), t).subtitle).toBe('video_upscale.status_encoding · tape.avi')
  })
})

describe('formatting', () => {
  it('formats trial lengths and long remaining times', () => {
    expect(formatPreviewLength(30, t)).toBe('video_upscale.preview_seconds(30)')
    expect(formatPreviewLength(60, t)).toBe('video_upscale.preview_minutes(1)')
    expect(formatUpscaleEta(42, t)).toBe('video_conversion.eta_seconds(42)')
    expect(formatUpscaleEta(3 * 3600 + 120, t)).toBe('video_upscale.eta_hours(3,2)')
  })
})

describe('trackUpscaleJob', () => {
  it('keeps a Tasks card with open and cancel until the job ends, then reports the trial result', async () => {
    vi.useFakeTimers()
    try {
      const done = job({preview: 2, status: 'done', items: [entry({status: 'done', progress: 100, outputPath: '/v/tape_AI_x2_preview_2s.mp4'})]})
      mocks.api.getUpscaleJob.mockResolvedValue({data: done})
      trackUpscaleJob(job({preview: 2, items: [entry({status: 'running', progress: 20})]}))
      await vi.advanceTimersByTimeAsync(0)
      expect(isUpscaleTaskFollowedHere('videoUpscale:j1')).toBe(true)
      const card = mocks.tasks.setTask.mock.calls[0][0] as unknown as {click: () => void; action: () => void; progress: number}
      expect(card.progress).toBe(20)
      card.click()
      expect(mocks.dialogs.openVideoUpscaleJob).toHaveBeenCalledWith('j1', undefined)

      await vi.advanceTimersByTimeAsync(1000)
      expect(mocks.tasks.removeTask).toHaveBeenCalledWith('task-1')
      expect(isUpscaleTaskFollowedHere('videoUpscale:j1')).toBe(false)
      expect(upscaleJobs.get('j1')?.status).toBe('done')
      expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({
        type: 'success', text: 'video_upscale.preview_ready', filePath: '/v/tape_AI_x2_preview_2s.mp4',
      }))
    } finally {
      vi.useRealTimers()
    }
  })

  it('does not report a cancellation started from this page', async () => {
    vi.useFakeTimers()
    try {
      mocks.api.cancelUpscale.mockResolvedValue({data: {cancelled: true}})
      mocks.api.getUpscaleJob.mockResolvedValue({data: job({id: 'j2', status: 'cancelled', items: [entry({status: 'cancelled'})]})})
      trackUpscaleJob(job({id: 'j2', items: [entry({status: 'downloading', downloadPercent: 5})]}))
      await vi.advanceTimersByTimeAsync(0)
      const card = mocks.tasks.setTask.mock.calls[0][0] as unknown as {action: () => void}
      card.action()
      expect(mocks.api.cancelUpscale).toHaveBeenCalledWith('j2')
      await vi.advanceTimersByTimeAsync(1000)
      expect(mocks.tasks.removeTask).toHaveBeenCalled()
      expect(mocks.notify).not.toHaveBeenCalled()
    } finally {
      vi.useRealTimers()
    }
  })

  it('ends a job the restarted server no longer knows', async () => {
    vi.useFakeTimers()
    try {
      mocks.api.getUpscaleJob.mockRejectedValue({response: {status: 404}})
      trackUpscaleJob(job({id: 'j3', items: [entry({status: 'done'}), entry({id: 2, status: 'running', etaSeconds: 9})]}))
      await vi.advanceTimersByTimeAsync(1000)
      expect(upscaleJobs.get('j3')).toMatchObject({status: 'error', items: [{status: 'done'}, {status: 'error', error: 'video_upscale.job_lost'}]})
      expect(mocks.tasks.removeTask).toHaveBeenCalledWith('task-1')
      expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({type: 'error'}))
    } finally {
      vi.useRealTimers()
    }
  })
})
