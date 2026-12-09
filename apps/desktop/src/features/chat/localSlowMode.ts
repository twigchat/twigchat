import { computed, shallowRef, type ComputedRef, type ShallowRef } from 'vue'
import type { TwitchMessage } from './conversation'

function repeatText(text: string) {
  // Ignore invisible padding and Chatterino's space-separated grapheme joiner suffix.
  return text
    .replace(/[\u200b\u2060\ufeff\u{e0000}]/gu, '')
    .replace(/[ \t]+/g, ' ')
    .trimEnd()
    .replace(/(?: \u034f)+$/u, '')
}

// Allow one insertion, deletion or substitution per 20 normalized Unicode code points.
export function nearlyIdentical(left: string, right: string) {
  if (left === right) return true

  const firstText = repeatText(left)
  const secondText = repeatText(right)

  if (firstText === secondText) return true

  const a = Array.from(firstText)
  const b = Array.from(secondText)
  const limit = Math.floor(Math.max(a.length, b.length) / 20)

  if (!limit || Math.abs(a.length - b.length) > limit) return false

  // Only this diagonal band can finish within the edit limit.
  let previous = Array.from({ length: b.length + 1 }, (_, column) => column)
  let current = previous.slice()

  for (let row = 1; row <= a.length; row++) {
    const first = Math.max(1, row - limit)
    const last = Math.min(b.length, row + limit)
    current[first - 1] = first === 1 ? row : limit + 1
    let best = current[first - 1]

    for (let column = first; column <= last; column++) {
      const substitution = previous[column - 1] + Number(a[row - 1] !== b[column - 1])
      current[column] = Math.min(substitution, previous[column] + 1, current[column - 1] + 1)
      best = Math.min(best, current[column])
    }

    if (best > limit) return false

    current[last + 1] = limit + 1
    const swap = previous
    previous = current
    current = swap
  }

  return previous[b.length] <= limit
}

type Sample = ShallowRef<string>
type Message = Pick<TwitchMessage, 'id' | 'senderId' | 'text'>

export function createSenderRepeats() {
  const latest = new Map<string, Sample>()
  const entries = new Map<string, { text: Sample; repeat?: ComputedRef<boolean> }>()

  function record(message: Message) {
    const existing = entries.get(message.id)

    if (existing) {
      // A Twitch echo can correct a provisional send. Its successor uses this same sample.
      existing.text.value = message.text
      return
    }

    const previous = latest.get(message.senderId)
    const text = shallowRef(message.text)
    const repeat = previous && computed(() => nearlyIdentical(previous.value, text.value))
    latest.set(message.senderId, text)
    entries.set(message.id, { text, repeat })
  }

  function stopUsing(message: Message) {
    if (latest.get(message.senderId) === entries.get(message.id)?.text)
      latest.delete(message.senderId)
  }

  function forget(message: Message) {
    stopUsing(message)
    entries.delete(message.id)
  }

  return {
    record,
    forget,
    stopUsing,
    isRepeat: (id: string) => entries.get(id)?.repeat?.value === true,
  }
}
