import { invoke } from '@tauri-apps/api/core'
import { shallowRef, watch } from 'vue'
import { nextDirectoryRequestOrder } from './directoryRequestOrder'
import type { ChannelProfile, JoinedChannel } from './useJoinedChannels'

export interface TwitchChannelResult extends ChannelProfile {
  isLive?: boolean
  title?: string
  gameName?: string
}

export function channelMatches(
  query: string,
  saved: readonly JoinedChannel[],
  results: readonly TwitchChannelResult[],
) {
  if (!query) return []

  const matches = new Map<string, ChannelProfile>()

  for (const profile of saved) {
    if (profile.login.includes(query) || profile.displayName.toLowerCase().includes(query)) {
      matches.set(profile.id, profile)
    }
  }

  // Updating an existing ID keeps its place while adopting Twitch's current name and avatar.
  for (const profile of results) {
    matches.set(profile.id, profile)
  }

  return Array.from(matches.values())
}

type SearchState =
  | { kind: 'idle' | 'searching' | 'error' }
  | { kind: 'ready'; channels: TwitchChannelResult[]; requestOrder: number }

export function useChannelSearch(
  query: () => string,
  account: () => string | undefined,
  platform: 'twitch' | 'kick',
) {
  const state = shallowRef<SearchState>({ kind: 'idle' })

  watch(
    [query, account],
    ([name, viewer], _, onCleanup) => {
      state.value = { kind: 'idle' }

      if (!name || !viewer) return

      let current = true
      const timer = window.setTimeout(async () => {
        state.value = { kind: 'searching' }

        try {
          const requestOrder = nextDirectoryRequestOrder()
          const channels =
            platform === 'kick'
              ? await invoke<TwitchChannelResult[]>('search_kick_channels', { query: name })
              : await invoke<TwitchChannelResult[]>('search_twitch_channels', {
                  viewerId: viewer,
                  query: name,
                })

          if (current) state.value = { kind: 'ready', channels, requestOrder }
        } catch {
          if (current) state.value = { kind: 'error' }
        }
      }, 250)

      onCleanup(() => {
        current = false
        window.clearTimeout(timer)
      })
    },
    { flush: 'sync' },
  )

  return state
}
