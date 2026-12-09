import type { SendMode } from './conversation'

// Every send counts toward the local limit for automatic repeats on this Twitch account.
export function createSendRate() {
  let recent: { at: number; viewer: string; room: string }[] = []

  return (viewer: string, room: string, mode: SendMode) => {
    const now = performance.now()
    recent = recent.filter(({ at }) => now - at < 30_000)

    if (mode === 'repeat') {
      const sends = recent.filter((entry) => entry.viewer === viewer)
      if (sends.length >= 20 || sends.some((entry) => entry.room === room && now - entry.at < 1000))
        return false
    }

    recent.push({ at: now, viewer, room })
    return true
  }
}
