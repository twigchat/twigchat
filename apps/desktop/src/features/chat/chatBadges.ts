import { invoke } from '@tauri-apps/api/core'
import { shallowReactive, watch, type InjectionKey, type Ref } from 'vue'
import type { ChannelAccess } from '../account/useTwitchAccount'
import type { JoinedChannel } from '../home/useJoinedChannels'

interface Artwork {
  title: string
  src: string
}

type Catalogue = Record<string, Artwork>
type Lookup = ((key: string) => Artwork | undefined) & { pending?: () => boolean }
export const chatBadgeLookup: InjectionKey<Lookup> = Symbol('chat badge artwork')

export function useChatBadges(
  access: Ref<ChannelAccess>,
  activeId: () => string | undefined,
  channels: Ref<JoinedChannel[]>,
): Lookup {
  const catalogues = shallowReactive(new Map<string, Catalogue>())
  const loading = shallowReactive(new Map<string, { viewer: ChannelAccess }>())

  async function load(viewer: Extract<ChannelAccess, { kind: 'viewer' }>, scope: string) {
    if (catalogues.has(scope) || loading.get(scope)?.viewer === viewer) return

    const request = { viewer }
    loading.set(scope, request)
    try {
      const catalogue = await invoke<Catalogue>('get_chat_badges', {
        viewerId: viewer.viewerId,
        broadcasterId: scope === 'global' ? undefined : scope,
      })

      if (loading.get(scope) === request) catalogues.set(scope, catalogue)
    } catch {
      // Labels stay visible. Reopening the channel or signing in retries the lookup.
    } finally {
      if (loading.get(scope) === request) loading.delete(scope)
    }
  }

  watch(
    [access, activeId],
    ([viewer, id]) => {
      if (viewer.kind !== 'viewer' || !id) return

      void load(viewer, 'global')
      void load(viewer, id)
    },
    { immediate: true },
  )

  watch(channels, (joined, previous) => {
    const retained = new Set(joined.map((channel) => channel.id))

    for (const { id } of previous) {
      if (retained.has(id)) continue

      catalogues.delete(id)
      loading.delete(id)
    }
  })

  const lookup: Lookup = (key) => {
    const room = activeId()

    return (room && catalogues.get(room)?.[key]) || catalogues.get('global')?.[key]
  }
  lookup.pending = () =>
    access.value.kind === 'viewer' && (loading.has('global') || loading.has(activeId() ?? ''))
  return lookup
}
