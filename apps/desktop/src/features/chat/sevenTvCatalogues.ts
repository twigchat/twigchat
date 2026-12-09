import { invoke } from '@tauri-apps/api/core'
import { shallowRef } from 'vue'
import type { JoinedChannel } from '../home/useJoinedChannels'
import type { Catalogue } from './publicEmotes'
import { SevenTvSets, refreshInterval, type Lookup } from './sevenTvSets'

const empty: Catalogue = new Map()
const firstRetryDelay = 30_000

export function pollSevenTv(sets: SevenTvSets, channel: JoinedChannel | undefined, offset: number) {
  const owner = channel ? `${channel.platform ?? 'twitch'}:${channel.id}` : 'global'
  const current = shallowRef(empty)
  let binding: string | null = null
  let closed = false
  let timer: ReturnType<typeof setTimeout>
  let request: Promise<Catalogue> | undefined
  let retryDelay = firstRetryDelay
  let nextOffset = offset

  function schedule(deadline: number) {
    if (closed) return

    const delay = deadline - Date.now()
    // Long provider cooldowns can exceed a WebView timer's signed 32-bit limit.
    timer = setTimeout(
      () => {
        if (Date.now() < deadline) schedule(deadline)
        else request = refresh()
      },
      Math.min(delay, 2_147_483_647),
    )
  }

  async function refresh() {
    let delay = refreshInterval
    const revision = sets.beginLookup()

    try {
      const result = await invoke<Lookup>('get_seven_tv_emotes', {
        broadcasterId: channel?.id,
        platform: channel?.platform,
      })

      if (closed) return current.value

      if (binding !== result.setId) {
        sets.release(owner, binding)
        binding = result.setId
        current.value = empty
      }

      const catalogue = await sets.read(owner, result, revision)

      if (!closed) current.value = catalogue

      retryDelay = firstRetryDelay
      delay += nextOffset
      nextOffset = 0
    } catch (error) {
      const retryAt =
        error && typeof error === 'object' && 'retryAt' in error ? error.retryAt : undefined
      delay = Math.max(retryDelay, typeof retryAt === 'number' ? retryAt - Date.now() : 0)
      retryDelay = Math.min(refreshInterval, retryDelay * 2)
      // A shared provider deadline can wake several rooms at once.
      nextOffset = offset
    } finally {
      request = undefined
      schedule(Date.now() + delay)
    }

    return current.value
  }

  request = refresh()

  return {
    snapshot: () => current.value,
    read: () => request ?? Promise.resolve(current.value),
    close() {
      closed = true
      clearTimeout(timer)
      sets.release(owner, binding)
    },
  }
}
