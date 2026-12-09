import { invoke } from '@tauri-apps/api/core'
import type { JoinedChannel } from './useJoinedChannels'

interface Broadcast {
  streamId?: string
  title?: string
  gameName?: string
}

interface ObservedBroadcast {
  id: string
  category?: string
}

export class StreamNotifications {
  private joined = new Map<string, JoinedChannel>()
  // A successful first read establishes the baseline. Null means it found the room offline.
  private lastBroadcast = new Map<string, ObservedBroadcast | null>()

  track(channels: JoinedChannel[]) {
    const next = new Map(channels.map((channel) => [channel.id, channel]))

    for (const channel of this.joined.values()) {
      if (next.get(channel.id)?.membershipId !== channel.membershipId) {
        this.lastBroadcast.delete(channel.membershipId)
      }
    }

    this.joined = next
  }

  beginRead() {
    const joinedAtStart = this.joined

    return (id: string, stream?: Broadcast, started = false) => {
      const channel = this.joined.get(id)

      if (!channel || channel.membershipId !== joinedAtStart.get(id)?.membershipId) return

      const key = channel.membershipId
      const previous = this.lastBroadcast.get(key)

      if (!stream) {
        // Keep a known broadcast ID if Twitch briefly omits a live room.
        if (previous === undefined) this.lastBroadcast.set(key, null)

        return
      }

      if (!stream.streamId) return

      const category = stream.gameName?.trim() || undefined
      const channelName = channel.displayName || channel.login
      if (previous?.id === stream.streamId) {
        const previousCategory = previous.category

        if (!category || category === previousCategory) return

        previous.category = category
        if (channel.categoryChangeNotifications && previousCategory) {
          void invoke('notify_category_change', { channelName, categoryName: category }).catch(
            () => {},
          )
        }

        return
      }

      this.lastBroadcast.set(key, { id: stream.streamId, category })

      if ((started || previous !== undefined) && !channel.goLiveMuted) {
        void invoke('notify_go_live', {
          ...(channel.platform === 'kick' && { platform: 'kick' }),
          channelLogin: channel.login,
          channelName,
          streamTitle: stream.title?.trim() ?? '',
        }).catch(() => {})
      }
    }
  }

  saw(channel: JoinedChannel, streamId: string) {
    return this.lastBroadcast.get(channel.membershipId)?.id === streamId
  }
}
