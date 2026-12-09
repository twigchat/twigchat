import { settleChat } from '../chat/settleChat.fixture'
import { draftField } from '../chat/draftField.fixture'
import { flushPromises } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import { nextTick } from 'vue'
import { openDesktop, timestamp } from './joinedChats.fixture'

function artwork(id: string) {
  return { id, src: `https://cdn.7tv.app/emote/${id}/1x.webp`, width: 64, height: 32 }
}

const pondHouse = artwork('01FC9T2SSG000AVDV7RKT04H7P')
const fernHouse = artwork('01F07P1CXR0004V54C00A616BW')
const globalEmote = artwork('global')

test.each(['base', 'overlay'])(
  'a Twitch emote with several overlays preserves the whole reaction if its %s fails',
  async (failure) => {
    const { app, open, feed } = openDesktop({
      emotes: () => ({
        Hat: { ...artwork('hat'), zeroWidth: true },
        Flower: { ...artwork('flower'), zeroWidth: true },
      }),
    })
    const text = 'Hat before Kappa  Hat Flower Hat then Flower'

    try {
      await flushPromises()
      feed('pond')({
        kind: 'message',
        id: 'reaction',
        senderId: '1',
        senderName: 'River',
        timestamp,
        text,
        fragments: [
          { kind: 'text', text: 'Hat before ' },
          { kind: 'emote', text: 'Kappa', src: '/kappa', fallbackSrc: '/still' },
          { kind: 'text', text: '  Hat Flower Hat then Flower' },
        ],
      })
      await open('pond')

      const row = app.get('[data-message-id="reaction"]')
      const stack = row.get('p [role="img"][aria-label="Kappa  Hat Flower Hat"]')
      expect(stack.findAll('img').map((image) => image.attributes('src'))).toEqual([
        '/kappa',
        artwork('hat').src,
        artwork('flower').src,
        artwork('hat').src,
      ])
      expect(row.get('p').element.textContent).toBe('Hat before  then Flower')

      feed('pond')({ kind: 'delete', eventId: 'remove', id: 'reaction' })
      await settleChat()
      expect(row.attributes('aria-description')).toBe('Deleted message')
      await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
      expect(draftField(app).text).toBe(text)

      if (failure === 'base') {
        await stack.get('img[src="/kappa"]').trigger('error')
        await stack.get('img[src="/still"]').trigger('error')
      } else {
        await stack.findAll('img')[2].trigger('error')
      }

      expect(row.get('p').element.textContent).toBe(text)
      expect(row.find('p [role="img"]').exists()).toBe(false)
      await draftField(app).fill('')
      await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
      expect(draftField(app).text).toBe(text)
    } finally {
      app.unmount()
    }
  },
)

test.each(['signed in', 'signed out'])(
  "reads each room's enabled 7TV names while %s",
  async (access) => {
    const emotes = vi.fn((id?: string) => {
      if (id === '51') return { '4House': pondHouse, Alias: pondHouse, Unavailable: null }
      if (id === '72') return { '4House': fernHouse }

      return { '4House': globalEmote, World: globalEmote, Unavailable: globalEmote }
    })
    const { app, open, feed } = openDesktop({ guest: access === 'signed out', emotes })
    const body = '4House  World Alias Unavailable 4house 4House! Personal 4House World'

    try {
      await flushPromises()

      for (const [login, house] of [
        ['pond', pondHouse],
        ['fern', fernHouse],
      ] as const) {
        feed(login)({
          kind: 'message',
          id: login,
          senderName: 'River',
          senderId: '1',
          timestamp,
          text: body,
          fragments: [
            { kind: 'text', text: '4Ho' },
            { kind: 'text', text: 'use  World Alias Unavailable 4house 4House! Personal ' },
            { kind: 'emote', text: '4House', src: '/twitch.png' },
            { kind: 'text', text: ' ' },
            { kind: 'literal', text: 'World' },
          ],
        })
        await open(login)
        await nextTick()

        const row = app.get('ol li')
        const images = row.findAll('p img')
        const expected = [house.src, globalEmote.src]

        if (login === 'pond') expected.push(pondHouse.src)
        else expected.push(globalEmote.src)
        expect(images.map((img) => img.attributes('src'))).toEqual([...expected, '/twitch.png'])
        expect(images[0].attributes('width')).toBe('64')
        expect(images[0].attributes('height')).toBe('32')
        await images[0].trigger('error')
        expect(row.get('p').element.textContent).toContain('4House  ')
        await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
        expect(draftField(app).text).toBe(body)
      }

      expect(emotes.mock.calls.map(([id]) => id ?? 'global').sort()).toEqual(['51', '72', 'global'])
    } finally {
      app.unmount()
    }
  },
)

test.each(['signed in', 'signed out'])(
  'global emotes survive an empty or failed room lookup while %s',
  async (access) => {
    const { app, open, feed } = openDesktop({
      guest: access === 'signed out',
      emotes(id) {
        if (id === '72') throw new Error('7TV unavailable')

        return id ? {} : { World: globalEmote }
      },
    })

    try {
      await flushPromises()
      for (const login of ['pond', 'fern']) {
        const text = 'World  Personal'
        feed(login)({
          kind: 'message',
          id: login,
          senderId: '1',
          senderName: 'River',
          timestamp,
          text,
          fragments: [{ kind: 'text', text }],
        })
        await open(login)
        const row = app.get('ol li')
        expect(row.get('p img[alt="World"]').attributes('src')).toBe(globalEmote.src)
        expect(row.get('p').element.textContent).toBe('  Personal')
        await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
        expect(draftField(app).text).toBe(text)
      }
    } finally {
      app.unmount()
    }
  },
)

test('a recovered global set reaches new messages in an already joined room', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
  let available = false
  const { app, open, feed } = openDesktop({
    emotes(id) {
      if (id) return {}
      if (!available) throw new Error('7TV unavailable')

      return { World: globalEmote }
    },
  })
  const sayWorld = (id: string) =>
    feed('fern')({
      kind: 'message',
      id,
      senderId: '1',
      senderName: 'River',
      timestamp,
      text: 'World',
      fragments: [{ kind: 'text', text: 'World' }],
    })

  try {
    await flushPromises()
    await open('fern')
    sayWorld('before')
    await nextTick()
    expect(app.get('[data-message-id="before"] p').text()).toBe('World')

    available = true
    await vi.advanceTimersByTimeAsync(30_000)
    await settleChat()

    sayWorld('after')
    await open('fern')
    await settleChat()
    expect(app.get('[data-message-id="after"] img[alt="World"]').attributes('src')).toBe(
      globalEmote.src,
    )
    expect(app.get('[data-message-id="before"] p').text()).toBe('World')
  } finally {
    app.unmount()
    vi.useRealTimers()
  }
})
