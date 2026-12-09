import { expect, test, vi } from 'vitest'
import { createRecentChatHistory } from './recentChatHistory'
import { recentTwitchMessages } from './recentTwitchMessages'

vi.mock('./recentTwitchMessages', () => ({ recentTwitchMessages: vi.fn() }))

test('simultaneous channel joins share the workspace request interval and closing cancels queued work', async () => {
  vi.useFakeTimers()
  vi.mocked(recentTwitchMessages).mockReset().mockResolvedValue([])
  const history = createRecentChatHistory()
  const closed = new AbortController()
  try {
    const first = history('pond', '1', Date.now(), new AbortController().signal, true)
    const second = history('fern', '2', Date.now(), new AbortController().signal, true)
    const third = history('reed', '3', Date.now(), closed.signal, true).catch(() => [])
    expect(recentTwitchMessages).toHaveBeenCalledTimes(1)
    closed.abort()
    await vi.advanceTimersByTimeAsync(999)
    expect(recentTwitchMessages).toHaveBeenCalledTimes(1)
    await vi.advanceTimersByTimeAsync(1)
    expect(recentTwitchMessages).toHaveBeenCalledTimes(2)
    await vi.advanceTimersByTimeAsync(30_000)
    await Promise.all([first, second, third])
    expect(vi.mocked(recentTwitchMessages).mock.calls.map(([login]) => login)).toEqual([
      'pond',
      'fern',
    ])
  } finally {
    vi.useRealTimers()
  }
})

test('the network deadline begins after the cooldown and rejects late results', async () => {
  vi.useFakeTimers()
  const history = createRecentChatHistory()
  vi.mocked(recentTwitchMessages).mockReset().mockResolvedValueOnce([])
  try {
    await history('pond', '1', Date.now(), new AbortController().signal, true)
    let finish!: (lines: Awaited<ReturnType<typeof recentTwitchMessages>>) => void
    vi.mocked(recentTwitchMessages).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve
        }),
    )
    const second = history('pond', '1', Date.now(), new AbortController().signal, false)
    await vi.advanceTimersByTimeAsync(30_000)
    expect(recentTwitchMessages).toHaveBeenCalledTimes(2)
    const signal = vi.mocked(recentTwitchMessages).mock.calls[1][3]
    expect(signal.aborted).toBe(false)
    await vi.advanceTimersByTimeAsync(3000)
    expect(signal.aborted).toBe(true)
    finish([
      {
        update: {
          kind: 'message',
          id: 'late',
          senderId: 'reader',
          senderName: 'Reed',
          text: 'Late backfill',
          timestamp: new Date().toISOString(),
        },
        deleted: false,
      },
    ])
    expect(await second).toEqual([])
  } finally {
    vi.useRealTimers()
  }
})
