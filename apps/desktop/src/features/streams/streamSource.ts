import type { JoinedChannel, StreamingPlatform } from '../home/useJoinedChannels'
import { previewKey } from '../preview/channels'

export interface StreamLink {
  url: string
}

export type PlayerChannel = Pick<JoinedChannel, 'login' | 'platform'> & { membershipId?: string }

export function playerChannelKey(channel: PlayerChannel) {
  return channel.membershipId ?? previewKey(channel)
}

export interface StreamSource {
  kind: 'twitch' | 'kick' | 'page'
  platform: StreamingPlatform
  channelKey: string
  title: string
  playerUrl: string
}

export function streamSource(channel: PlayerChannel, link?: StreamLink): StreamSource | undefined {
  const platform = channel.platform ?? 'twitch'
  const address =
    link?.url ??
    (platform === 'kick'
      ? `https://player.kick.com/${encodeURIComponent(channel.login)}`
      : 'https://player.twitch.tv/')
  const url = URL.parse(address)
  const host = url?.hostname.replace(/\.$/, '')

  if (
    !url ||
    url.protocol !== 'https:' ||
    url.username ||
    url.password ||
    host === 'localhost' ||
    host?.endsWith('.localhost') ||
    url.origin === location.origin
  ) {
    return
  }

  if (!link) {
    if (platform === 'twitch') url.searchParams.set('channel', channel.login)
    url.searchParams.set('autoplay', 'true')
    url.searchParams.set('muted', 'false')
  }

  let kind: StreamSource['kind'] = 'page'
  if (
    url.origin === 'https://player.twitch.tv' ||
    (url.origin === 'https://clips.twitch.tv' && url.pathname === '/embed')
  ) {
    kind = 'twitch'
    url.searchParams.set('parent', location.hostname)
  } else if (url.origin === 'https://player.kick.com' && /^\/[^/]+\/?$/.test(url.pathname)) {
    kind = 'kick'
  }

  return {
    kind,
    platform,
    channelKey: playerChannelKey(channel),
    title: link?.url ?? `${platform === 'kick' ? 'Kick' : 'Twitch'} stream for ${channel.login}`,
    playerUrl: url.href,
  }
}
