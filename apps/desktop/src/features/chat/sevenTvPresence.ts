import { Channel, invoke } from '@tauri-apps/api/core'
import type { Artwork, Catalogue, FindEmote } from './publicEmotes'

export interface PresenceUser {
  platform: 'twitch' | 'kick'
  id: string
}

function userKey(user: PresenceUser) {
  return `${user.platform}:${user.id}`
}

type PresenceEvent =
  | { kind: 'reset' }
  | { kind: 'set'; setId: string; emotes: Record<string, Artwork | null> }
  | { kind: 'grant'; setId: string; senders: PresenceUser[]; active: boolean }

function remember<T>(cache: Map<string, T>, id: string, value: T, limit: number) {
  cache.delete(id)
  cache.set(id, value)
  if (cache.size > limit) cache.delete(cache.keys().next().value!)
}

export function createSevenTvPresence() {
  const sets = new Map<string, Catalogue>()
  const senders = new Map<string, Set<string>>()
  let channel: Channel<PresenceEvent> | undefined
  let subscribed = ''
  let pending: PresenceUser[] = []
  let pendingKey = ''
  let syncing = false

  function clear() {
    sets.clear()
    senders.clear()
  }

  function receive(event: PresenceEvent) {
    if (event.kind === 'reset') return clear()
    if (event.kind === 'set') {
      remember(sets, event.setId, new Map(Object.entries(event.emotes)), 128)
      return
    }

    for (const sender of event.senders) {
      const id = userKey(sender)
      const granted = senders.get(id) ?? new Set<string>()
      if (event.active) {
        if (granted.size < 8) granted.add(event.setId)
        remember(senders, id, granted, 1024)
      } else {
        granted.delete(event.setId)
        if (!granted.size) senders.delete(id)
      }
    }
  }

  async function sync() {
    if (syncing) return
    syncing = true
    try {
      // Coalesce workspace restore and serialize membership changes across IPC.
      await Promise.resolve()
      while (pendingKey !== subscribed) {
        const rooms = pending
        subscribed = pendingKey
        let onEvent: Channel<PresenceEvent> | undefined
        if (!rooms.length) {
          channel = undefined
          clear()
        } else if (!channel) {
          const listener = new Channel<PresenceEvent>()
          listener.onmessage = (event) => {
            if (channel === listener) receive(event)
          }
          channel = listener
          onEvent = listener
        }
        await invoke('watch_seven_tv_channels', { rooms, onEvent })
      }
    } catch {
      channel = undefined
      subscribed = ''
      clear()
    } finally {
      syncing = false
    }
  }

  function watchRooms(rooms: PresenceUser[]) {
    const unique = new Map(rooms.map((room) => [userKey(room), room]))
    const keys = [...unique.keys()].sort()
    pending = keys.map((key) => unique.get(key)!)
    pendingKey = keys.join(',')
    void sync()
  }

  function forSender(sender: PresenceUser): FindEmote | undefined {
    const granted = senders.get(userKey(sender))
    if (!granted) return

    return (name) => {
      for (const set of granted) {
        const art = sets.get(set)?.get(name)
        if (art) return art
      }
    }
  }

  return { watchRooms, forSender }
}
