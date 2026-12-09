import { invoke } from '@tauri-apps/api/core'
import type { ChatUpdate } from './conversation'

const recentMessagesSite = 'https://recent-messages.robotty.de'
export const recentMessagesPrivacy = recentMessagesSite + '/privacy'

interface HistoricalLine {
  update: Extract<ChatUpdate, { kind: 'message' | 'notice' }>
  deleted: boolean
}

export async function recentTwitchMessages(
  channel: string,
  broadcasterId: string,
  before: number,
  signal: AbortSignal,
) {
  const url = new URL('/api/v2/recent-messages/' + encodeURIComponent(channel), recentMessagesSite)
  url.search = new URLSearchParams({ limit: '100', before: String(before) }).toString()
  const response = await fetch(url, { signal, credentials: 'omit', referrerPolicy: 'no-referrer' })
  if (!response.ok) return []

  const data = (await response.json()) as { messages?: unknown }
  if (!Array.isArray(data.messages) || signal.aborted) return []

  const lines = data.messages.slice(-100).filter((line) => typeof line === 'string')
  if (!lines.length) return []

  return invoke<HistoricalLine[]>('decode_recent_messages', {
    channel,
    broadcasterId,
    lines,
  })
}
