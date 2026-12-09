import { invoke } from '@tauri-apps/api/core'
import { ref, shallowRef } from 'vue'
import type { StreamLink } from '../streams/streamSource'

export type StreamingPlatform = 'twitch' | 'kick'

export interface ChannelProfile {
  /** Older saved profiles belong to Twitch. */
  platform?: StreamingPlatform
  id: string
  login: string
  displayName: string
  avatarUrl: string
}

export interface JoinedChannel extends ChannelProfile {
  membershipId: string
  keepConnection?: boolean
  localSlowMode?: boolean
  mentionSoundsMuted?: boolean
  goLiveMuted?: boolean
  categoryChangeNotifications?: boolean
  streamLinks?: StreamLink[]
}

export type ChannelPreference =
  | 'keepConnection'
  | 'localSlowMode'
  | 'mentionSoundsMuted'
  | 'goLiveMuted'
  | 'categoryChangeNotifications'

export function isJoinedChannel(profile: ChannelProfile): profile is JoinedChannel {
  return 'membershipId' in profile
}

export function isTwitchChannel(channel: ChannelProfile) {
  return (channel.platform ?? 'twitch') === 'twitch'
}

export function useJoinedChannels() {
  const channels = shallowRef<JoinedChannel[]>([])
  const error = ref('')
  let latestRead = 0

  async function refresh() {
    const read = ++latestRead

    try {
      const saved = await invoke<JoinedChannel[]>('list_joined_channels')

      if (read === latestRead) channels.value = saved
    } catch {
      if (read === latestRead) error.value = "Couldn't read the saved channels on this PC."
    }
  }

  async function leave(channel: JoinedChannel) {
    try {
      await invoke('leave_channel', {
        id: channel.id,
        membershipId: channel.membershipId,
        ...(channel.platform && { platform: channel.platform }),
      })
    } catch {
      error.value = `Couldn't remove ${channel.displayName || channel.login} from this PC.`

      return false
    }

    channels.value = channels.value.filter((saved) => saved.membershipId !== channel.membershipId)
    void refresh()

    return true
  }

  async function updateProfile(membershipId: string, profile: ChannelProfile) {
    try {
      await invoke('update_joined_channel_profile', { membershipId, profile })
    } catch {
      // Keep the last saved profile while its chat is open.
      return
    }

    await refresh()
  }

  async function setChannelPreference(
    channel: JoinedChannel,
    preference: ChannelPreference,
    enabled: boolean,
  ) {
    try {
      await invoke('set_channel_preference', {
        membershipId: channel.membershipId,
        preference,
        enabled,
      })
      await refresh()
    } catch {
      error.value = `Couldn't save the setting for ${channel.login}.`
    }
  }

  async function moveChannel(membershipId: string, target: string, after: boolean) {
    try {
      await invoke('move_joined_channel', { membershipId, target, after })
      await refresh()
    } catch {
      error.value = "Couldn't save the channel order on this PC."
    }
  }

  return { channels, error, refresh, leave, updateProfile, setChannelPreference, moveChannel }
}
