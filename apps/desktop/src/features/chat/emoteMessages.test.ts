import { settleChat } from './settleChat.fixture'
import { draftField } from './draftField.fixture'
import { mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import replay from '../../../tests/fixtures/twitch-emotes.json'
import LiveChat from './LiveChat.vue'
import { createConversation } from './conversation'
import type { MessageFragment } from './messageFragment'
import { resolveMessageEmotes } from './publicEmotes'

const body = '🐸 e\u0301  Kappa Kappa @Pond!'
const animated = 'https://static-cdn.jtvnw.net/emoticons/v2/25/animated/dark/1.0'
const still = 'https://static-cdn.jtvnw.net/emoticons/v2/25/static/dark/1.0'

test('catalogue emotes following a native Kick marker keep their position and surrounding text', () => {
  const wave = {
    kind: 'emote' as const,
    text: 'Wave',
    src: 'https://files.kick.com/emotes/42/fullsize',
  }
  const line = {
    id: 'one',
    senderId: '1',
    senderName: 'River',
    timestamp: '',
    text: 'é [emote:42:Wave] Okayeg is here',
    fragments: [
      { kind: 'text' as const, text: 'é ' },
      wave,
      { kind: 'text' as const, text: ' Okayeg is here' },
    ],
  }
  const resolved = resolveMessageEmotes(line, (name) =>
    name === 'Okayeg' ? { id: '7tv', src: '/7tv', width: 32, height: 32 } : undefined,
  )
  expect(resolved.text).toBe(line.text)
  expect(resolved.fragments?.map(({ kind, text }) => [kind, text])).toEqual([
    ['text', 'é '],
    ['emote', 'Wave'],
    ['text', ' '],
    ['emote', 'Okayeg'],
    ['text', ' is here'],
  ])
})

function readEmoteMessage() {
  const room = createConversation('pond', vi.fn())
  room.receive({ kind: 'joined' })
  room.receive({
    kind: 'message',
    id: 'reaction',
    senderId: '11',
    senderName: 'Fern',
    timestamp: '2026-11-28T18:30:00Z',
    text: body,
    fragments: [
      { kind: 'text', text: '🐸 e\u0301  Kappa ' },
      { kind: 'emote', text: 'Kappa', src: animated, fallbackSrc: still },
      { kind: 'text', text: ' ' },
      { kind: 'literal', text: '@Pond' },
      { kind: 'text', text: '!' },
    ],
  })

  const view = mount(LiveChat, { props: { conversation: room } })

  return { room, view, row: view.get('ol li') }
}

test('only the marked Kappa becomes an image and the deleted row still copies its exact text', async () => {
  const { room, view, row } = readEmoteMessage()
  const message = row.get('p')
  expect(message.get('img[alt="Kappa"]').attributes('src')).toBe(animated)
  expect(message.element.textContent).toBe('🐸 e\u0301  Kappa  @Pond!')
  const beforeEmote = document.createRange()
  beforeEmote.selectNodeContents(message.element)
  beforeEmote.setEndBefore(message.get('img').element)
  expect(beforeEmote.toString()).toBe('🐸 e\u0301  Kappa ')

  room.receive({ kind: 'delete', eventId: 'delete', id: 'reaction' })
  await settleChat()

  expect(row.attributes('aria-description')).toBe('Deleted message')
  expect(row.get('p img').attributes('alt')).toBe('Kappa')
  await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
  expect(draftField(view).text).toBe(body)
  view.unmount()
})

test('an unavailable animation falls back to static once, then shows the original name in place', async () => {
  const { view, row } = readEmoteMessage()
  await row.get('p img').trigger('error')
  expect(row.get('p img').attributes('src')).toBe(still)
  await row.get('p img').trigger('error')

  expect(row.find('p img').exists()).toBe(false)
  expect(row.get('p').element.textContent).toBe(body)
  await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
  expect(draftField(view).text).toBe(body)
  view.unmount()
})

test.each(['guest', 'signedIn'] as const)(
  '%s reads the same marked occurrences and copies the Unicode message into an editable draft',
  async (reader) => {
    const room = createConversation('pond', reader === 'guest' ? undefined : vi.fn())
    room.receive({ kind: 'joined' })
    room.receive({
      kind: 'message',
      id: 'unicode',
      senderId: '6',
      senderName: 'Fern',
      timestamp: '2026-11-28T18:30:00Z',
      text: replay.text,
      fragments: replay[reader] as MessageFragment[],
    })
    const view = mount(LiveChat, { props: { conversation: room } })
    const row = view.get('ol li')
    const draft = draftField(view)
    const paragraph = row.get('p')
    const visibleParts = Array.from(paragraph.element.childNodes, (node) => {
      if (node instanceof HTMLImageElement) return `[${node.alt}]`

      return node.nodeType === Node.TEXT_NODE ? node.textContent : ''
    })
    expect(visibleParts.join('')).toBe('🐸 e\u0301 [Kappa] [Keepo] Kappa [Kappa]')
    await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
    expect(draft.text).toBe('🐸 e\u0301 Kappa Keepo Kappa Kappa')

    if (reader === 'guest') {
      await paragraph.get('img').trigger('error')
      expect(paragraph.get('img').attributes('src')).toBe(still)
      await paragraph.get('img').trigger('error')
      expect(paragraph.findAll('img').map((image) => image.attributes('alt'))).toEqual([
        'Keepo',
        'Kappa',
      ])
      expect(paragraph.element.textContent).toBe('🐸 e\u0301 Kappa  Kappa ')

      await draft.fill('')
      await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
      expect(draft.text).toBe(replay.text)
    }

    expect(draft.readOnly).toBe(false)
    await draft.fill('an edited draft')
    expect(room.draft).toBe('an edited draft')
    expect(view.get<HTMLButtonElement>('button[aria-label="Send message"]').element.disabled).toBe(
      reader === 'guest',
    )
    view.unmount()
  },
)
