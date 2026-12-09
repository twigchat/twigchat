import type { EmoteFragment } from './messageFragment'

const providers: Record<string, string> = {
  'static-cdn.jtvnw.net': 'Twitch',
  'files.kick.com': 'Kick',
  'cdn.7tv.app': '7TV',
  'cdn.betterttv.net': 'BetterTTV',
  'cdn.frankerfacez.com': 'FrankerFaceZ',
}

export function emoteTooltip(emote: EmoteFragment, provider?: string) {
  const host = emote.src.match(/^https:\/\/([^/]+)\//)?.[1]
  return [
    emote.text,
    provider ?? providers[host ?? ''],
    emote.zeroWidth ? 'Overlay' : undefined,
    emote.width && emote.height ? `${emote.width} × ${emote.height}` : undefined,
  ]
    .filter(Boolean)
    .join('\n')
}
