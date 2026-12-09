import type { ChatUpdate } from './conversation'

type Clear = Extract<ChatUpdate, { kind: 'clear' | 'clear-sender' }>

// Date parses the timezone and whole milliseconds. Preserve the remaining Twitch nanoseconds.
export function eventTime(timestamp: string) {
  const milliseconds = Date.parse(timestamp)

  if (!Number.isFinite(milliseconds)) return

  const fraction = /\.(\d+)/.exec(timestamp)?.[1] ?? ''

  return BigInt(milliseconds) * 1_000_000n + BigInt(fraction.slice(3, 9).padEnd(6, '0'))
}

export class ClearTimes {
  private room = 0n
  private expiredReplays = 0n
  private readonly senders = new Map<string, bigint>()

  constructor(private readonly limit: number) {}

  forSender(senderId: string) {
    const sender = this.senders.get(senderId) ?? 0n

    return sender > this.room ? sender : this.room
  }

  allows(senderId: string, time: bigint) {
    return time > this.expiredReplays && time > this.forSender(senderId)
  }

  record(event: Clear) {
    const time = eventTime(event.timestamp)

    if (time === undefined) return

    if (event.kind === 'clear') {
      if (time <= this.room) return

      this.room = time
    } else {
      if (time <= this.forSender(event.senderId)) return

      this.senders.delete(event.senderId)
      this.senders.set(event.senderId, time)

      if (this.senders.size > this.limit) {
        const oldest = this.senders.keys().next().value!
        const retired = this.senders.get(oldest)!
        this.senders.delete(oldest)

        // Once a sender's cutoff is evicted, expire equally old replays across the feed.
        if (retired > this.expiredReplays) this.expiredReplays = retired
      }
    }

    return time
  }
}
