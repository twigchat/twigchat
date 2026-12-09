import { invoke } from '@tauri-apps/api/core'
import {
  computed,
  onScopeDispose,
  ref,
  shallowReactive,
  watch,
  type InjectionKey,
  type Ref,
} from 'vue'
import type { JoinedChannel } from '../home/useJoinedChannels'
import type { ChannelAccess } from './useTwitchAccount'

interface AvatarBatch {
  avatars?: Record<string, string>
  retryAt?: number
}

export const profileAvatarsKey: InjectionKey<ReturnType<typeof useProfileAvatars>> =
  Symbol('Twitch profile avatars')
export const kickProfileAvatarsKey: InjectionKey<ReturnType<typeof useProfileAvatars>> =
  Symbol('Kick profile avatars')

export function useProfileAvatars(access: Ref<ChannelAccess>, channels: Ref<JoinedChannel[]>) {
  const saved = computed(() => new Map(channels.value.map(({ id, avatarUrl }) => [id, avatarUrl])))
  const cached = shallowReactive(new Map<string, string>())
  const displayed = new Map<string, number>()
  let timer: ReturnType<typeof setTimeout> | undefined
  let loading = false
  let stopped = false
  let nextRead = 0
  const unavailableUntil = ref(0)

  function needsPhoto(id: string) {
    return access.value.kind === 'viewer' && !saved.value.get(id) && !cached.has(id)
  }

  function schedule() {
    if (stopped || loading || timer !== undefined || ![...displayed.keys()].some(needsPhoto)) return

    timer = setTimeout(read, Math.max(150, nextRead - Date.now()))
  }

  async function read() {
    timer = undefined
    const viewer = access.value
    if (viewer.kind !== 'viewer') return

    const kick = viewer.platform === 'kick'
    const userIds = [...displayed.keys()].filter(needsPhoto).slice(0, kick ? 50 : 100)
    if (!userIds.length) return

    loading = true
    try {
      const args = { viewerId: viewer.viewerId, userIds }
      const batch: AvatarBatch = kick
        ? { avatars: await invoke<Record<string, string>>('get_kick_profile_avatars', args) }
        : await invoke<AvatarBatch>('get_profile_avatars', args)

      if (stopped || viewer !== access.value) return

      nextRead = Math.max(Date.now() + 1_000, (batch.retryAt ?? 0) * 1_000)
      unavailableUntil.value = batch.retryAt ? nextRead : 0
      if (batch.avatars) {
        for (const id of userIds) cached.set(id, batch.avatars[id] ?? '')

        // Keep current rows stable and bound the memory spent on previous conversations.
        for (const id of cached.keys()) {
          if (cached.size <= 1_000) break
          if (!displayed.has(id)) cached.delete(id)
        }
      }
    } catch {
      if (viewer === access.value) {
        nextRead = Date.now() + 60_000
        unavailableUntil.value = nextRead
      }
    } finally {
      loading = false
      schedule()
    }
  }

  function show(id: string) {
    displayed.set(id, (displayed.get(id) ?? 0) + 1)
    if (needsPhoto(id)) schedule()

    return () => {
      const remaining = displayed.get(id)! - 1

      if (remaining) displayed.set(id, remaining)
      else displayed.delete(id)
    }
  }

  watch(
    access,
    (viewer, previous) => {
      if (viewer.platform === 'kick' && viewer.kind !== previous.kind) {
        for (const [id, photo] of cached) if (!photo) cached.delete(id)
      }
      clearTimeout(timer)
      timer = undefined
      nextRead = 0
      unavailableUntil.value = 0
      schedule()
    },
    { flush: 'sync' },
  )
  watch(saved, schedule)
  onScopeDispose(() => {
    stopped = true
    clearTimeout(timer)
  })

  return {
    show,
    pending: (id: string) => Date.now() >= unavailableUntil.value && needsPhoto(id),
    url: (id: string) => saved.value.get(id) || cached.get(id) || undefined,
  }
}
