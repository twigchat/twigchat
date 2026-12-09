import { invoke } from '@tauri-apps/api/core'
import { computed } from 'vue'
import type { JoinedChannel } from '../home/useJoinedChannels'
import { cachedCatalogue, cachedEmoteCatalogue, type CachedCatalogue } from './cachedEmoteCatalogue'
import type { EmoteGroup } from './draft'
import { matchingEmotes } from './draftEmotes'
import { kickDefaultArtwork } from './kickEmotes'
import type { Artwork, Catalogue, FindEmote } from './publicEmotes'
import { pollSevenTv } from './sevenTvCatalogues'
import { SevenTvSets } from './sevenTvSets'
import { createSevenTvPresence, type PresenceUser } from './sevenTvPresence'

function lookup(channel: Catalogue, global: Catalogue): FindEmote {
  return (name) => (channel.has(name) ? channel.get(name) : global.get(name))
}

function* entries(channel: Catalogue, global: Catalogue, personal?: Catalogue) {
  if (personal?.size) yield* personal
  for (const entry of channel) {
    if (!personal?.get(entry[0])) yield entry
  }

  for (const entry of global) {
    if (!channel.has(entry[0]) && !personal?.get(entry[0])) yield entry
  }
}

function byPriority(lookups: FindEmote[]): FindEmote {
  return (name) => {
    for (const find of lookups) {
      const artwork = find(name)

      if (artwork) return artwork
    }
  }
}

export interface RoomEmotes {
  kickDefaults?: Pick<CachedCatalogue, 'snapshot'>
  initial(onPartial?: (find: FindEmote) => void): Promise<FindEmote>
  current(): FindEmote
  forSender(id: string): FindEmote | undefined
  suggest(prefix: string, personalSevenTv?: Catalogue): EmoteGroup[]
  active(): boolean
}

export function createRoomEmotes() {
  const sets = new SevenTvSets()
  const presence = createSevenTvPresence()
  const kickDefaults = cachedCatalogue(
    (login: string) => invoke<Record<string, Artwork>>('get_kick_default_emotes', { login }),
    kickDefaultArtwork,
  )

  function twitchCatalogues(id?: string) {
    return {
      BetterTTV: cachedEmoteCatalogue('get_better_ttv_emotes', id),
      FrankerFaceZ: cachedEmoteCatalogue('get_franker_face_z_emotes', id),
    }
  }

  const rooms = new Map<
    string,
    { broadcaster: PresenceUser; source: RoomEmotes; revisit(): void; close(): void }
  >()
  let global: ReturnType<typeof pollSevenTv> | undefined
  let twitchGlobal: ReturnType<typeof twitchCatalogues> | undefined
  let nextOffset = 0

  function watchRooms() {
    presence.watchRooms(Array.from(rooms.values(), (room) => room.broadcaster))
  }

  function twitchProviders(id: string) {
    const shared = (twitchGlobal ??= twitchCatalogues())
    const room = twitchCatalogues(id)

    return (['BetterTTV', 'FrankerFaceZ'] as const).map((name) => ({
      name,
      channel: room[name],
      global: shared[name],
    }))
  }

  function join(channel: JoinedChannel): RoomEmotes {
    const { membershipId, id, platform = 'twitch' } = channel
    const existing = rooms.get(membershipId)

    if (existing) return existing.source

    global ??= pollSevenTv(sets, undefined, 60_000)
    const sevenTv = pollSevenTv(sets, channel, nextOffset)
    if (platform === 'kick') void kickDefaults.read(channel.login)
    nextOffset = (nextOffset + 1000) % 60_000
    const providers = [
      { name: '7TV', channel: sevenTv, global },
      ...(platform === 'kick' ? [] : twitchProviders(id)),
    ]
    const current = computed(() =>
      byPriority(
        providers.map(({ channel, global }) => lookup(channel.snapshot(), global.snapshot())),
      ),
    )

    const source: RoomEmotes = {
      kickDefaults: platform === 'kick' ? kickDefaults : undefined,
      async initial(onPartial) {
        // Start every read together. Publish snapshots in name-resolution order.
        const pending = providers.map(async ({ channel, global }) => {
          const [local, shared] = await Promise.all([channel.read(), global.read()])

          return lookup(local, shared)
        })
        const ready: FindEmote[] = []

        for (const provider of pending) {
          ready.push(await provider)

          if (ready.length < pending.length) onPartial?.(byPriority([...ready]))
        }

        return byPriority(ready)
      },
      current: () => current.value,
      forSender: (id) => presence.forSender({ platform, id }),
      suggest: (prefix, personalSevenTv) =>
        providers.map(({ name, channel, global }) => ({
          provider: name,
          emotes: matchingEmotes(
            entries(
              channel.snapshot(),
              global.snapshot(),
              name === '7TV' ? personalSevenTv : undefined,
            ),
            prefix,
          ),
        })),
      active: () => rooms.get(membershipId)?.source === source,
    }

    rooms.set(membershipId, {
      broadcaster: { platform, id },
      source,
      close: sevenTv.close,
      revisit() {
        if (platform === 'kick') void kickDefaults.read(channel.login)
        for (const { name, channel, global } of providers) {
          if (name === '7TV') continue

          void channel.read()
          void global.read()
        }
      },
    })

    watchRooms()
    return source
  }

  function leave(membershipId: string) {
    rooms.get(membershipId)?.close()
    rooms.delete(membershipId)
    watchRooms()

    if (!rooms.size) {
      global?.close()
      global = undefined
      twitchGlobal = undefined
      nextOffset = 0
    }
  }

  return {
    join,
    leave,
    revisit: (membershipId: string) => rooms.get(membershipId)?.revisit(),
    close() {
      for (const id of rooms.keys()) leave(id)
    },
  }
}
