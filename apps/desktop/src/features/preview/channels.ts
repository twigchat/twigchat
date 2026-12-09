import type { AvatarArtwork } from '../../ui/UiAvatar.vue'
import type { StreamingPlatform } from '../home/useJoinedChannels'

export interface PreviewChannel {
  platform?: StreamingPlatform
  login: string
  title: string
  category: string
  audience: number
  artwork: AvatarArtwork
  live: boolean
}

export function previewKey(channel: Pick<PreviewChannel, 'platform' | 'login'>) {
  return channel.platform === 'kick' ? `kick:${channel.login}` : channel.login
}

export const previewChannels: PreviewChannel[] = [
  {
    login: 'okayeg',
    title: 'Back at the pond',
    category: 'Just Chatting',
    audience: 2137,
    artwork: 'okayeg',
    live: true,
  },
  {
    login: 'snailpace',
    title: 'One more run',
    category: 'Retro',
    audience: 84,
    artwork: 'snail',
    live: true,
  },
  {
    login: 'nightshiftfm',
    title: 'After-hours vinyl',
    category: 'Music',
    audience: 36,
    artwork: 'music',
    live: false,
  },
  {
    platform: 'kick',
    login: 'pondside',
    title: 'Sketching by the pond',
    category: 'Art',
    audience: 62,
    artwork: 'okayeg',
    live: true,
  },
]
