import { invoke } from '@tauri-apps/api/core'
import { watch, type Ref } from 'vue'
import type { EmoteGrant } from '../account/useTwitchAccount'
import type { ChannelReader } from '../home/channelReader'
import type { JoinedChannel } from '../home/useJoinedChannels'
import type { EmoteFragment } from './messageFragment'
import { refreshInterval } from './sevenTvSets'

interface Lookup {
  result: Promise<ReadonlyMap<string, EmoteFragment>>
  expires: number
}

export function useViewerEmotes(
  grant: Ref<EmoteGrant | undefined>,
  active: () => ChannelReader | undefined,
  channels: Ref<JoinedChannel[]>,
) {
  const cache = new Map<string, Lookup>()

  watch(grant, () => cache.clear(), { flush: 'sync' })
  watch(
    channels,
    (next, previous) => {
      const retained = new Set(next.map((channel) => channel.membershipId))

      for (const channel of previous) {
        if (!retained.has(channel.membershipId)) cache.delete(channel.membershipId)
      }
    },
    { flush: 'sync' },
  )

  function lookup(viewer: EmoteGrant, channel: JoinedChannel) {
    const cached = cache.get(channel.membershipId)

    if (cached && cached.expires > Date.now()) return cached

    const entry: Lookup = {
      expires: Infinity,
      result: invoke<EmoteFragment[]>('get_viewer_emotes', {
        ...viewer,
        broadcasterId: channel.id,
      }).then((items) => {
        entry.expires = Date.now() + refreshInterval

        return new Map(items.map((item) => [item.text, item]))
      }),
    }
    cache.set(channel.membershipId, entry)

    return entry
  }

  watch(
    [grant, () => active()?.channel, () => active()?.conversation],
    ([viewer, channel, room], _, onCleanup) => {
      if (!viewer || !channel || !room) return

      let open = true
      let timer: ReturnType<typeof setTimeout>
      onCleanup(() => {
        open = false
        clearTimeout(timer)
        room.setViewerEmotes(undefined)
      })

      const refresh = async () => {
        const entry = lookup(viewer, channel)
        room.loadingViewerEmotes(entry.result)

        try {
          const emotes = await entry.result

          if (!open || cache.get(channel.membershipId) !== entry) return

          room.setViewerEmotes(emotes)
          timer = setTimeout(refresh, Math.max(0, entry.expires - Date.now()))
        } catch {
          if (cache.get(channel.membershipId) === entry) cache.delete(channel.membershipId)
          if (!open) return

          room.setViewerEmotes(undefined)
          timer = setTimeout(refresh, 60_000)
        }
      }

      void refresh()
    },
    { immediate: true, flush: 'sync' },
  )
}
