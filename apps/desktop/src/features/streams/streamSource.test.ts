import { expect, test } from 'vitest'
import { streamSource, type PlayerChannel } from './streamSource'

const kick: PlayerChannel = { platform: 'kick', login: 'river', membershipId: 'kick-membership' }
const twitch: PlayerChannel = { login: 'river', membershipId: 'twitch-membership' }

test('Open live selects the player for the joined channel, including older Twitch profiles', () => {
  const first = streamSource(kick)!
  const second = streamSource(twitch)!
  expect(first).toMatchObject({
    channelKey: kick.membershipId,
    title: 'Kick stream for river',
    kind: 'kick',
    playerUrl: 'https://player.kick.com/river?autoplay=true&muted=false',
  })
  expect(second).toMatchObject({ channelKey: twitch.membershipId, kind: 'twitch' })
  const url = new URL(second.playerUrl)
  expect(url.hostname).toBe('player.twitch.tv')
  expect(url.searchParams.get('channel')).toBe('river')
  expect(url.searchParams.get('parent')).toBe(location.hostname)
})

test('saved links keep the membership that opened them, including cross-platform player links', () => {
  const link = { url: 'https://player.kick.com/another-channel?muted=true' }
  expect(streamSource(twitch, link)).toMatchObject({
    platform: 'twitch',
    channelKey: twitch.membershipId,
    kind: 'kick',
    playerUrl: link.url,
  })
  expect(streamSource(kick, { url: 'https://kick.com/river' })?.kind).toBe('page')
  expect(streamSource(kick, { url: 'https://player.kick.com.example.org/river' })?.kind).toBe(
    'page',
  )
  expect(streamSource(kick, { url: 'https://someone@player.kick.com/river' })).toBeUndefined()
})
