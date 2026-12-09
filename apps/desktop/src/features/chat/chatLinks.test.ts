import { expect, it } from 'vitest'
import { chatBody } from './chatLinks'

it('opens the address without eating surrounding punctuation or changing the copied text', () => {
  const text = '🐸 (example.org/wiki/Room_(chat)). Then https://example.org?room=1!'
  const parts = chatBody(text)

  expect(parts?.map((part) => part.text).join('')).toBe(text)
  expect(parts?.filter((part) => part.kind === 'link').map((part) => part.href)).toEqual([
    'https://example.org/wiki/Room_(chat)',
    'https://example.org/?room=1',
  ])
})

it('leaves email addresses, unsupported schemes and credential-bearing URLs as text', () => {
  const text = 'me@example.org ftp://example.org file:///example.org https://alice@example.org'

  expect(chatBody(text)).toEqual([{ kind: 'text', text }])
})

it('keeps typed Twitch fragments intact alongside a link', () => {
  const emote = { kind: 'emote' as const, text: 'Kappa', src: 'https://example.org/emote' }
  const literal = { kind: 'literal' as const, text: 'site.org' }
  const parts = chatBody('Kappasite.org www.example.org', [
    emote,
    literal,
    { kind: 'text', text: ' www.example.org' },
  ])

  expect(parts).toEqual([
    emote,
    literal,
    { kind: 'text', text: ' ' },
    { kind: 'link', text: 'www.example.org', href: 'https://www.example.org/' },
  ])
})

it('opens mentions in prose and Twitch mention fragments without splitting URLs or emails', () => {
  const text =
    '(@AL_99), see example.org/@other and hello@host.tld @this_name_is_too_long_for_twitch'
  const parts = chatBody(text)
  expect(parts?.map((part) => part.text).join('')).toBe(text)
  expect(parts?.filter((part) => part.kind === 'mention')).toEqual([
    { kind: 'mention', login: 'al_99', text: '@AL_99' },
  ])
  expect(chatBody('@Somebody', [{ kind: 'literal', text: '@Somebody' }])).toEqual([
    { kind: 'mention', login: 'somebody', text: '@Somebody' },
  ])
})

it('preserves complete Kick handles in prose and fragments while leaving links intact', () => {
  const text = '(@Pond-Racer_2), see kick.com/@other-room or email info@pond-racer.com'
  const parts = chatBody(text, undefined, true)
  expect(parts?.map((part) => part.text).join('')).toBe(text)
  expect(parts?.filter((part) => part.kind === 'mention')).toEqual([
    { kind: 'mention', text: '@Pond-Racer_2', login: 'pond-racer_2' },
  ])
  expect(chatBody('@Pond-Racer', [{ kind: 'literal', text: '@Pond-Racer' }], true)).toEqual([
    { kind: 'mention', text: '@Pond-Racer', login: 'pond-racer' },
  ])
  expect(chatBody('@Pond-Racer')).toEqual([
    { kind: 'mention', text: '@Pond', login: 'pond' },
    { kind: 'text', text: '-Racer' },
  ])
  const tooLong = '@' + 'a'.repeat(25) + '-r'
  expect(chatBody(tooLong, undefined, true)).toEqual([{ kind: 'text', text: tooLong }])
})
