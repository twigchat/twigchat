import { recentTwitchMessages } from './recentTwitchMessages'

const channelCooldown = 30_000
const requestInterval = 1000

function waitUntil(deadline: number, signal: AbortSignal) {
  return new Promise<void>((resolve, reject) => {
    function abort() {
      clearTimeout(timer)
      reject(signal.reason)
    }
    const timer = setTimeout(
      () => {
        signal.removeEventListener('abort', abort)
        resolve()
      },
      Math.max(0, deadline - Date.now()),
    )
    signal.addEventListener('abort', abort, { once: true })
    if (signal.aborted) abort()
  })
}

// One workspace owns the budget across reader replacements and account changes.
export function createRecentChatHistory() {
  const nextChannelRequest = new Map<string, number>()
  let nextRequest = 0

  return async (
    channel: string,
    broadcasterId: string,
    before: number,
    signal: AbortSignal,
    initial: boolean,
  ) => {
    if (!initial) await waitUntil(Date.now() + requestInterval, signal)
    while (!signal.aborted) {
      const deadline = Math.max(nextRequest, nextChannelRequest.get(broadcasterId) ?? 0)
      if (deadline > Date.now()) {
        await waitUntil(deadline, signal)
        continue
      }

      const now = Date.now()
      for (const [id, deadline] of nextChannelRequest) {
        if (deadline <= now) nextChannelRequest.delete(id)
      }
      nextChannelRequest.set(broadcasterId, now + channelCooldown)
      nextRequest = now + requestInterval

      const controller = new AbortController()
      const abort = () => controller.abort(signal.reason)
      signal.addEventListener('abort', abort, { once: true })
      const timeout = setTimeout(() => controller.abort(), 3000)
      try {
        const lines = await recentTwitchMessages(channel, broadcasterId, before, controller.signal)
        return controller.signal.aborted ? [] : lines
      } finally {
        clearTimeout(timeout)
        signal.removeEventListener('abort', abort)
      }
    }
    return []
  }
}
