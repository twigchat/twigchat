import { invoke } from '@tauri-apps/api/core'
import { shallowRef, watch } from 'vue'
import {
  ChannelStream,
  type StreamDescription,
  type StreamDetails,
  type StreamEvent,
} from './channelStream'
import { nextDirectoryRequestOrder } from './directoryRequestOrder'
import { StreamNotifications } from './streamNotifications'
import type { JoinedChannel, StreamingPlatform } from './useJoinedChannels'
import type { TwitchChannelResult } from './useTwitchChannelSearch'

type LiveStream = Omit<StreamDetails, 'live'> & { id: string; streamId?: string }
type StreamRead =
  | {
      kind: 'ready'
      streams: LiveStream[]
      channelInfo?: (StreamDescription & { id: string; isLive?: boolean })[]
      retryAt?: number
    }
  | { kind: 'rate-limited'; retryAt: number }

interface SearchResults {
  channels: readonly TwitchChannelResult[]
  requestOrder: number
}

const refreshInterval = 60_000

function pollStreams(
  viewerId: string,
  publish: (streams: ReadonlyMap<string, StreamDetails>) => void,
  platform: StreamingPlatform,
) {
  const batchLimit = platform === 'kick' ? 50 : 100
  const channels = new Map<string, ChannelStream>()
  const notifications = new StreamNotifications()
  let memberships = new Map<string, string>()
  let wanted = new Set<string>()
  let stopped = false
  let inFlight: Set<string> | undefined
  let allowedAt = 0
  let timer: number | undefined

  async function read(ids: string[]) {
    inFlight = new Set(ids)
    const order = nextDirectoryRequestOrder()
    const observeBroadcast = notifications.beginRead()
    const requested = new Map(ids.map((id) => [id, channels.get(id)]))
    const detailIds = ids.filter((id) => channels.get(id)?.needsInfo)
    let reply: StreamRead | undefined

    try {
      if (platform === 'kick') {
        const rows = await invoke<(LiveStream & { isLive: boolean })[]>(
          'get_kick_channel_streams',
          { broadcasterIds: ids },
        )
        reply = {
          kind: 'ready',
          streams: rows
            .filter((row) => row.isLive)
            .map((row) => ({ ...row, streamId: row.startedAt })),
          channelInfo: rows,
        }
      } else {
        reply = await invoke<StreamRead>('get_channel_streams', {
          viewerId,
          broadcasterIds: ids,
          ...(detailIds.length ? { detailIds } : {}),
        })
      }
    } catch {
      // The next refresh retries a failed read. Chat delivery is independent.
    }

    if (stopped) return

    const now = Date.now()
    const live = new Map(reply?.kind === 'ready' ? reply.streams.map((row) => [row.id, row]) : [])
    const info =
      reply?.kind === 'ready' && reply.channelInfo
        ? new Map(reply.channelInfo.map((row) => [row.id, row]))
        : undefined

    if (reply?.retryAt) allowedAt = Math.max(allowedAt, reply.retryAt * 1000)
    if (reply?.kind === 'rate-limited' && allowedAt <= now) {
      // Twitch's reset has already passed. Space retries if it keeps returning 429.
      allowedAt = now + 1_000
    }

    const nextRead = reply?.kind === 'rate-limited' ? allowedAt : now + refreshInterval

    for (const id of ids) {
      const channel = channels.get(id)

      if (!channel || channel !== requested.get(id) || channel.eventOrder > order) continue

      channel.refreshAt = nextRead

      const row = live.get(id)
      const started = channel.pendingStart
      if (started) {
        observeBroadcast(
          id,
          { streamId: started, title: row?.streamId === started ? row.title : undefined },
          true,
        )
        // A stale row from the previous broadcast must never generate a second alert.
        if (!row || row.streamId === started) channel.pendingStart = undefined
      }
      const description = info?.get(id)
      if (description?.isLive !== undefined)
        channel.fromSearch(description, order, now + refreshInterval)
      if (info && detailIds.includes(id)) channel.fromChannelInfo(description, order)
      // The stream directory can lag the start event. Retry for its first count.
      const matchesStart = !started || row?.streamId === started
      channel.fromStreams(matchesStart ? row : undefined, order, now + refreshInterval)
      if (reply?.kind === 'ready' && matchesStart) {
        channel.lastReadLive = !!row
        observeBroadcast(id, row)
      }
    }

    inFlight = undefined
    refresh()
  }

  function refresh() {
    window.clearTimeout(timer)
    const now = Date.now()
    const due: { id: string; refreshAt: number }[] = []
    const visible = new Map<string, StreamDetails>()
    let next = Infinity

    for (const [id, channel] of channels) {
      if (!wanted.has(id)) {
        if (channel.discardAt <= now) channels.delete(id)
        else next = Math.min(next, channel.discardAt)

        continue
      }

      const eligibleAt = Math.max(channel.refreshAt, allowedAt)
      const needsRead = channel.needsRefresh(document.hidden)
      const refreshing = !!inFlight?.has(id) || (needsRead && eligibleAt <= now)
      visible.set(id, channel.details(now, refreshing))
      next = Math.min(next, channel.nextExpiry(now))

      if (channel.membershipId && !memberships.has(id)) continue
      if (inFlight || !needsRead) continue

      if (eligibleAt > now) next = Math.min(next, eligibleAt)
      else due.push({ id, refreshAt: channel.refreshAt })
    }

    publish(visible)

    if (Number.isFinite(next))
      timer = window.setTimeout(refresh, Math.min(next - now, 2_147_483_647))
    if (due.length) {
      // Give channels that missed a batch first use of the next request.
      if (due.length > batchLimit) due.sort((a, b) => a.refreshAt - b.refreshAt)
      void read(due.slice(0, batchLimit).map((channel) => channel.id))
    }
  }

  function track(saved: JoinedChannel[], matches: SearchResults, searchChanged: boolean) {
    notifications.track(saved)
    wanted = new Set([...saved, ...matches.channels].map((channel) => channel.id))

    for (const id of wanted) {
      if (!channels.has(id)) channels.set(id, new ChannelStream())
    }

    const previous = memberships
    memberships = new Map(saved.map((channel) => [channel.id, channel.membershipId]))
    for (const [id, membership] of previous) {
      if (membership !== memberships.get(id)) {
        if (wanted.has(id)) channels.set(id, new ChannelStream())
        else channels.delete(id)
      }
    }
    for (const channel of saved) {
      const state = channels.get(channel.id)!
      state.membershipId = channel.membershipId
      state.categoryChangeNotifications = !!channel.categoryChangeNotifications
    }

    if (searchChanged) {
      const expires = Date.now() + refreshInterval

      for (const match of matches.channels) {
        channels.get(match.id)?.fromSearch(match, matches.requestOrder, expires)
      }
    }

    refresh()
  }

  function receive(channel: JoinedChannel, event: StreamEvent) {
    const state = channels.get(channel.id) ?? new ChannelStream()

    if (state.membershipId && state.membershipId !== channel.membershipId) return

    state.membershipId = channel.membershipId
    channels.set(channel.id, state)

    if (event.kind === 'stream-watch') {
      if (state.watchingStarts === event.active) return

      state.watchingStarts = event.active
    } else {
      if (state.pendingStart === event.streamId || notifications.saw(channel, event.streamId))
        return

      state.pendingStart = event.streamId
      state.fromSearch({ isLive: true }, nextDirectoryRequestOrder(), Date.now() + refreshInterval)
      if (allowedAt > Date.now()) {
        // A limited title lookup must not delay a confirmed start notification.
        notifications.beginRead()(channel.id, { streamId: event.streamId }, true)
      }
    }

    state.lastReadLive = undefined
    state.eventOrder = nextDirectoryRequestOrder()
    state.refreshAt = 0
    // An exact join can emit before its saved membership reaches the sidebar.
    if (memberships.get(channel.id) === channel.membershipId) refresh()
    else state.discardAt = Math.max(state.discardAt, Date.now() + refreshInterval)
  }

  document.addEventListener('visibilitychange', refresh)

  function stop() {
    stopped = true
    window.clearTimeout(timer)
    document.removeEventListener('visibilitychange', refresh)
  }

  return { track, receive, stop }
}

export function useChannelStreams(
  viewerId: () => string | undefined,
  joined: () => JoinedChannel[],
  platform: StreamingPlatform = 'twitch',
) {
  const streams = shallowRef<ReadonlyMap<string, StreamDetails>>(new Map())
  const results = shallowRef<SearchResults>({ channels: [], requestOrder: 0 })
  let active: ReturnType<typeof pollStreams> | undefined

  watch(
    viewerId,
    (viewer, _, onCleanup) => {
      results.value = { channels: [], requestOrder: 0 }
      streams.value = new Map()

      if (!viewer) return

      const session = pollStreams(
        viewer,
        (snapshot) => {
          streams.value = snapshot
        },
        platform,
      )
      active = session
      const stopWatching = watch(
        [joined, results],
        ([saved, matches], [, previous]) => {
          session.track(saved, matches, matches !== previous)
        },
        { immediate: true },
      )

      onCleanup(() => {
        stopWatching()
        session.stop()
        active = undefined
      })
    },
    { immediate: true, flush: 'sync' },
  )

  function showSearchResults(channels: readonly TwitchChannelResult[], requestOrder = 0) {
    results.value = { channels, requestOrder }
  }

  function receiveStreamEvent(channel: JoinedChannel, event: StreamEvent) {
    active?.receive(channel, event)
  }

  return { streams, showSearchResults, receiveStreamEvent }
}
