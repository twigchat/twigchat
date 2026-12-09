import { mount, flushPromises } from '@vue/test-utils'
import { afterEach, expect, test, vi } from 'vitest'
import { check, type Update } from '@tauri-apps/plugin-updater'
import { useAppUpdates } from './useAppUpdates'

vi.mock('@tauri-apps/plugin-updater', () => ({ check: vi.fn() }))

afterEach(() => {
  vi.useRealTimers()
  vi.resetAllMocks()
})

function open(enabled = true) {
  let updates!: ReturnType<typeof useAppUpdates>
  const app = mount({
    setup() {
      updates = useAppUpdates(enabled)
      return () => null
    },
  })
  return {
    app,
    get updates() {
      return updates
    },
  }
}

function available() {
  return {
    version: '1.1.0',
    download: vi.fn().mockResolvedValue(undefined),
    install: vi.fn().mockResolvedValue(undefined),
    close: vi.fn().mockResolvedValue(undefined),
  } as unknown as Update
}

test('downloads automatically, then waits for the reader to choose restart', async () => {
  vi.useFakeTimers()
  const update = available()
  vi.mocked(check).mockResolvedValue(update)
  const { app, updates } = open()
  await vi.advanceTimersByTimeAsync(15_000)
  expect(update.download).toHaveBeenCalledOnce()
  expect(updates.readyVersion.value).toBe('1.1.0')
  expect(update.install).not.toHaveBeenCalled()
  await updates.install()
  expect(update.install).toHaveBeenCalledOnce()
  app.unmount()
})

test('offline checks and failed downloads retry without presenting a ready update', async () => {
  vi.useFakeTimers()
  const failed = available()
  vi.mocked(failed.download).mockRejectedValue(new Error('signature did not verify'))
  vi.mocked(check)
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValueOnce(failed)
    .mockResolvedValue(null)
  const { app, updates } = open()
  await vi.advanceTimersByTimeAsync(15_000)
  await vi.advanceTimersByTimeAsync(4 * 60 * 60 * 1000)
  expect(updates.readyVersion.value).toBe('')
  expect(failed.close).toHaveBeenCalledOnce()
  await vi.advanceTimersByTimeAsync(4 * 60 * 60 * 1000)
  expect(check).toHaveBeenCalledTimes(3)
  app.unmount()
})

test('unmounting during download releases it and does not publish an update or another timer', async () => {
  vi.useFakeTimers()
  let finish!: () => void
  const update = available()
  vi.mocked(update.download).mockReturnValue(
    new Promise<void>((resolve) => {
      finish = resolve
    }),
  )
  vi.mocked(check).mockResolvedValue(update)
  const { app, updates } = open()
  await vi.advanceTimersByTimeAsync(15_000)
  app.unmount()
  finish()
  await flushPromises()
  expect(update.close).toHaveBeenCalledOnce()
  expect(updates.readyVersion.value).toBe('')
  expect(vi.getTimerCount()).toBe(0)
})

test('installation failure keeps the downloaded update available for a retry', async () => {
  vi.useFakeTimers()
  const update = available()
  vi.mocked(update.install)
    .mockRejectedValueOnce(new Error('installer failed'))
    .mockResolvedValue(undefined)
  vi.mocked(check).mockResolvedValue(update)
  const { app, updates } = open()
  await vi.advanceTimersByTimeAsync(15_000)
  await updates.install()
  expect(updates.error.value).toContain('Try again')
  expect(updates.readyVersion.value).toBe('1.1.0')
  await updates.install()
  expect(update.install).toHaveBeenCalledTimes(2)
  expect(updates.error.value).toBe('')
  app.unmount()
})

test('browser previews do not request desktop updates', async () => {
  vi.useFakeTimers()
  const { app } = open(false)
  await vi.advanceTimersByTimeAsync(24 * 60 * 60 * 1000)
  expect(check).not.toHaveBeenCalled()
  app.unmount()
})
