import { invoke } from '@tauri-apps/api/core'
import type { ChatLine } from './conversation'

const origin = 'https://bestlogs.lurkology.com'

async function read(path: string, signal: AbortSignal) {
  const response = await fetch(origin + path, {
    signal,
    credentials: 'omit',
    referrerPolicy: 'no-referrer',
    redirect: 'error',
  })
  if (response.status === 404) return
  if (!response.ok) throw new Error('Could not read the archive.')
  return response.json()
}

export function channelArchive(
  channel: string,
  login: string,
  user: Pick<ChatLine, 'senderId' | 'senderName'>,
) {
  if (![channel, login].every((name) => /^[a-z0-9_]{1,25}$/i.test(name)))
    throw new Error('Invalid Twitch login.')

  const months = new Map<string, ChatLine[]>()
  return {
    async available(signal: AbortSignal): Promise<string[]> {
      const data = await read('/list?' + new URLSearchParams({ channel, user: login }), signal)
      if (!data) return []
      if (!Array.isArray(data.availableLogs)) throw new Error('Invalid archive index.')
      const available = new Set<string>()
      for (const { year, month } of data.availableLogs) {
        const key = String(year) + '-' + String(month).padStart(2, '0')
        if (/^\d{4}-(0[1-9]|1[0-2])$/.test(key)) available.add(key)
      }
      return Array.from(available).sort().reverse()
    },
    async messages(month: string, signal: AbortSignal) {
      const cached = months.get(month)
      if (cached) return cached
      const data = await read(
        `/channel/${channel}/user/${login}/${month.replace('-', '/')}?json=1`,
        signal,
      )
      if (data && !Array.isArray(data.messages)) throw new Error('Invalid archive messages.')
      const byId = new Map<string, ChatLine>()
      const raw: string[] = []
      for (const message of data?.messages ?? []) {
        if (
          typeof message?.id === 'string' &&
          typeof message.text === 'string' &&
          Number.isFinite(Date.parse(message.timestamp))
        ) {
          byId.set(message.id, {
            id: message.id,
            senderId: user.senderId,
            senderName:
              (typeof message.displayName === 'string' && message.displayName) || user.senderName,
            senderLogin: login,
            text: message.text,
            fragments: [{ kind: 'text', text: message.text }],
            timestamp: message.timestamp,
          })
          if (typeof message.raw === 'string') raw.push(message.raw)
        }
      }
      // One native decode per batch reuses the live IRC rules for badges, replies and emote spans.
      for (let i = 0; i < raw.length; i += 256) {
        signal.throwIfAborted()
        const decoded = await invoke<ChatLine[]>('decode_archived_messages', {
          channel,
          lines: raw.slice(i, i + 256),
        })
        for (const line of decoded) {
          if (byId.has(line.id)) byId.set(line.id, line)
        }
      }
      signal.throwIfAborted()
      const rows = [...byId.values()]
      rows.sort((a, b) => Date.parse(a.timestamp) - Date.parse(b.timestamp))
      if (months.size >= 3) months.delete(months.keys().next().value!)
      months.set(month, rows)
      return rows
    },
  }
}

// Archive months are UTC. A local calendar day can span two of them.
export function todayRange(now: Date) {
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate())
  const end = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1)
  const months = new Set([
    start.toISOString().slice(0, 7),
    new Date(+end - 1).toISOString().slice(0, 7),
  ])
  return { start: +start, end: +end, months }
}
