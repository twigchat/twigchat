import { settleChat } from '../chat/settleChat.fixture'
import { draftField } from '../chat/draftField.fixture'
import { flushPromises } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import { nextTick } from 'vue'
import { invokeCommand, openDesktop, pond, timestamp } from './joinedChats.fixture'
import { createRoomEmotes } from '../chat/roomEmotes'

function art(id: string) {
  return { id, src: `https://cdn.7tv.app/emote/${id}/1x.webp`, width: 32, height: 32 }
}

function line(id: string, text = '4House  Later', senderId = '1') {
  return {
    kind: 'message' as const,
    id,
    text,
    senderId,
    senderName: 'River',
    timestamp,
    fragments: [{ kind: 'text' as const, text }],
  }
}

function delayed<T>() {
  let finish!: (value: T) => void
  const promise = new Promise<T>((resolve) => {
    finish = resolve
  })

  return { promise, finish }
}

const period = 15 * 60_000

test('Kick and Twitch rooms with the same broadcaster ID share only the global 7TV catalogue', async () => {
  invokeCommand.mockReset().mockImplementation(async (command, args) => {
    if (command !== 'get_seven_tv_emotes') return {}
    if (args && 'broadcasterId' in args && args.broadcasterId) {
      const owner = 'platform' in args && args.platform === 'kick' ? 'kick-room' : 'twitch-room'
      return { kind: 'ready', setId: owner, emotes: { Wave: art(owner) } }
    }

    return { kind: 'ready', setId: 'global', emotes: { World: art('global') } }
  })
  const catalogues = createRoomEmotes()
  try {
    const kick = catalogues.join({ ...pond, platform: 'kick', membershipId: 'kick-pond' })
    const findKick = await kick.initial()
    expect(findKick('Wave')).toEqual(art('kick-room'))
    expect(findKick('World')).toEqual(art('global'))
    expect(
      kick.suggest('W').map(({ provider, emotes }) => [provider, emotes.map((e) => e.text)]),
    ).toEqual([['7TV', ['Wave', 'World']]])
    expect(invokeCommand.mock.calls.map(([command]) => command)).toEqual([
      'get_seven_tv_emotes',
      'get_seven_tv_emotes',
      'get_kick_default_emotes',
      'watch_seven_tv_channels',
    ])

    const twitch = catalogues.join(pond)
    const findTwitch = await twitch.initial()
    expect(findTwitch('Wave')).toEqual(art('twitch-room'))
    expect(findTwitch('World')).toEqual(art('global'))
    expect(
      invokeCommand.mock.calls.filter(([name]) => name === 'get_seven_tv_emotes'),
    ).toHaveLength(3)
    const subscription = invokeCommand.mock.calls.find(
      ([name]) => name === 'watch_seven_tv_channels',
    )?.[1]
    const events = subscription && 'onEvent' in subscription && subscription.onEvent
    if (
      !events ||
      typeof events !== 'object' ||
      !('onmessage' in events) ||
      typeof events.onmessage !== 'function'
    )
      throw new Error('Expected the shared 7TV event connection')
    const grant = { kind: 'grant', setId: 'personal', senders: [{ platform: 'kick', id: '90' }] }
    events.onmessage({ kind: 'set', setId: 'personal', emotes: { House: art('personal') } })
    events.onmessage({ ...grant, active: true })
    expect(kick.forSender('90')?.('House')).toEqual(art('personal'))
    expect(twitch.forSender('90')).toBeUndefined()
    events.onmessage({ ...grant, active: false })
    expect(kick.forSender('90')).toBeUndefined()
    catalogues.leave(pond.membershipId)
    expect(kick.current()('Wave')).toEqual(art('kick-room'))
  } finally {
    catalogues.close()
  }
})

test('delayed public providers fill the same signed-out row in priority order and preserve Twitch fragments', async () => {
  const first = delayed<Record<string, ReturnType<typeof art>>>()
  const last = delayed<Record<string, ReturnType<typeof art>>>()
  const { app, open, feed } = openDesktop({
    guest: true,
    emotes: () => ({ Both: art('seven') }),
    betterTtv: (id) => (id === '51' ? first.promise : { Global: art('global') }),
    frankerFaceZ: (id) => (id === '51' ? last.promise : {}),
  })
  try {
    await flushPromises()
    await open('pond')
    const text = 'Both  Wave Global Dance Both'
    feed('pond')({
      ...line('mixed', text),
      fragments: [
        { kind: 'text', text: 'Both  Wave Global Dance ' },
        { kind: 'emote', text: 'Both', src: '/twitch' },
      ],
    })
    await nextTick()
    const row = app.get('[data-message-id="mixed"]')
    const artwork = () => row.findAll('p img').map((image) => image.attributes('src'))
    expect(artwork()).toEqual([art('seven').src, '/twitch'])
    first.finish({ Both: art('bttv'), Wave: art('pond') })
    await settleChat()
    expect(artwork()).toEqual([art('seven').src, art('pond').src, art('global').src, '/twitch'])
    last.finish({ Both: art('other'), Wave: art('shadowed'), Dance: art('ffz') })
    await settleChat()
    expect(artwork()).toEqual([
      art('seven').src,
      art('pond').src,
      art('global').src,
      art('ffz').src,
      '/twitch',
    ])
    await row.get('[data-tooltip="Copy to draft"]').trigger('click')
    expect(draftField(app).text).toBe(text)
  } finally {
    app.unmount()
  }
})

test.each(['betterTtv', 'frankerFaceZ'] as const)(
  '%s shares its global request, rests while idle and applies a refreshed name to new lines only',
  async (provider) => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
    let version = 1
    const reads = vi.fn((id?: string) => ({ Wave: art((id ?? 'global') + version) }))
    const { app, open, feed, changeAccount } = openDesktop({ [provider]: reads })

    try {
      await flushPromises()
      await open('pond')
      feed('pond')(line('first', 'Wave'))
      changeAccount({ kind: 'signed-out', generation: 1 })
      await flushPromises()
      await open('fern')
      expect(reads.mock.calls.map(([id]) => id ?? 'global').sort()).toEqual(['51', '72', 'global'])
      version++
      reads.mockClear()
      await vi.advanceTimersByTimeAsync(period * 2)
      expect(reads).not.toHaveBeenCalled()
      reads.mockImplementationOnce(() => {
        throw new Error('Channel lookup unavailable')
      })
      await open('pond')
      await flushPromises()
      expect(reads.mock.calls.map(([id]) => id ?? 'global').sort()).toEqual(['51', 'global'])
      feed('pond')(line('during-outage', 'Wave'))
      await open('pond')
      expect(reads).toHaveBeenCalledTimes(2)
      await vi.advanceTimersByTimeAsync(60_000)
      expect(reads).toHaveBeenCalledTimes(2)
      await open('pond')
      await flushPromises()
      expect(reads).toHaveBeenLastCalledWith('51')
      feed('pond')(line('second', 'Wave'))
      await settleChat()
      expect(app.get('[data-message-id="first"] p img').attributes('src')).toBe(art('511').src)
      expect(app.get('[data-message-id="during-outage"] p img').attributes('src')).toBe(
        art('511').src,
      )
      expect(app.get('[data-message-id="second"] p img').attributes('src')).toBe(art('512').src)
    } finally {
      app.unmount()
      vi.useRealTimers()
    }
  },
)

test('the original lookup fills the retained gray row without a new arrival', async () => {
  const first = delayed<Record<string, ReturnType<typeof art>>>()
  const { app, open, feed, changeAccount } = openDesktop({
    emotes: (id) => (id === '51' ? first.promise : {}),
  })

  try {
    await flushPromises()
    const post = feed('pond')
    post(line('gray'))
    post(line('cleared', '4House', '2'))
    await open('pond')
    expect(app.get('[data-message-id="gray"] p').text()).toBe('4House  Later')
    post({ kind: 'delete', id: 'gray', eventId: 'delete' })
    post({ kind: 'clear-sender', senderId: '2', eventId: 'clear', timestamp })
    changeAccount({ kind: 'signed-out', generation: 1 })
    await flushPromises()
    const original = app.get('[data-message-id="gray"]').element
    first.finish({ '4House': art('first') })
    await settleChat()

    const row = app.get('[data-message-id="gray"]')
    expect(row.element).toBe(original)
    expect(row.classes()).toContain('deleted')
    expect(row.get('img[alt="4House"]').attributes('src')).toBe(art('first').src)
    expect(app.get('[data-message-id="cleared"]').classes()).toContain('deleted')
    expect(
      app.get('[aria-label="Open pond chat"]').attributes('aria-description') ?? '',
    ).not.toContain('Unread')
    await row.get('button[data-tooltip="Copy to draft"]').trigger('click')
    expect(draftField(app).text).toBe('4House  Later')
  } finally {
    app.unmount()
  }
})

test('refreshes are staggered and a replay cannot remap either an image or plain text', async () => {
  vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
  let version = 1
  const reads = vi.fn((id?: string) => {
    if (!id) return {}
    if (version === 1 || id === '72') return { '4House': art(id) }

    return { '4House': art('new'), Later: art('later') }
  })
  const { app, open, feed } = openDesktop({ guest: true, emotes: reads })

  try {
    await flushPromises()
    const post = feed('pond')
    post(line('first'))
    await open('pond')
    const original = app.get('[data-message-id="first"]').element
    version++
    reads.mockClear()
    await vi.advanceTimersByTimeAsync(period)
    await flushPromises()
    expect(reads.mock.calls.filter(([id]) => id)).toHaveLength(1)
    await vi.advanceTimersByTimeAsync(60_000)
    await flushPromises()
    expect(reads.mock.calls.map(([id]) => id ?? 'global').sort()).toEqual(['51', '72', 'global'])
    post(line('first'))
    post(line('second'))
    feed('fern')(line('other-room'))
    await settleChat()
    const first = app.get('[data-message-id="first"]')
    expect(first.element).toBe(original)
    expect(first.get('p img').attributes('src')).toBe(art('51').src)
    expect(first.get('p').element.textContent).toBe('  Later')
    expect(
      app
        .get('[data-message-id="second"]')
        .findAll('p img')
        .map((i) => i.attributes('src')),
    ).toEqual([art('new').src, art('later').src])
    await open('fern')
    const fern = app.get('[data-message-id="other-room"] p')
    expect(fern.get('img').attributes('src')).toBe(art('72').src)
    expect(fern.element.textContent).toBe('  Later')
  } finally {
    app.unmount()
    vi.useRealTimers()
  }
})

test('only a matching binding survives a failed refresh and retries wait for the provider', async () => {
  vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
  let failReplacement!: () => void
  const pending = new Promise<never>((_, reject) => {
    failReplacement = () => reject({ retryAt: Date.now() + 120_000 })
  })
  let attempt = 0
  const lookup = vi.fn((id?: string) => {
    if (id !== '51') return { kind: 'ready', setId: id ?? 'global', emotes: {} }

    attempt++
    if (attempt === 1) return { kind: 'ready', setId: 'old', emotes: { '4House': art('original') } }
    if (attempt === 2) return { kind: 'bound', setId: 'old' }
    if (attempt === 3) return { kind: 'bound', setId: 'replacement' }
    if (attempt === 4)
      return { kind: 'ready', setId: 'replacement', emotes: { '4House': art('new') } }

    return { kind: 'ready', setId: null, emotes: {} }
  })
  const { app, open, feed } = openDesktop({
    lookup,
    readSet(id) {
      if (id === 'old') throw new Error('Temporary failure')
      return pending
    },
  })

  try {
    await flushPromises()
    await open('pond')
    const post = feed('pond')
    await vi.advanceTimersByTimeAsync(period)
    post(line('same'))
    await nextTick()
    expect(app.get('[data-message-id="same"] img').attributes('src')).toBe(art('original').src)
    await vi.advanceTimersByTimeAsync(30_000)
    post(line('waiting'))
    await settleChat()
    expect(app.get('[data-message-id="waiting"] p').text()).toBe('4House  Later')
    failReplacement()
    await flushPromises()
    await vi.advanceTimersByTimeAsync(119_999)
    expect(attempt).toBe(3)
    await vi.advanceTimersByTimeAsync(1)
    post(line('recovered'))
    await settleChat()
    expect(app.get('[data-message-id="recovered"] img').attributes('src')).toBe(art('new').src)
    await vi.advanceTimersByTimeAsync(period)
    post(line('removed'))
    await settleChat()
    expect(app.get('[data-message-id="removed"] p').text()).toBe('4House  Later')
    expect(app.get('[data-message-id="waiting"] p').text()).toBe('4House  Later')
    expect(app.get('[data-message-id="same"] img').attributes('src')).toBe(art('original').src)
  } finally {
    app.unmount()
    vi.useRealTimers()
  }
})

test("a rejoined channel ignores the previous membership's reader and outstanding lookup", async () => {
  const first = delayed<Record<string, ReturnType<typeof art>>>()
  const second = delayed<Record<string, ReturnType<typeof art>>>()
  let attempt = 0
  const { app, open, feed } = openDesktop({
    lookup: (id) =>
      id === '51'
        ? { kind: 'bound', setId: 'pond' }
        : { kind: 'ready', setId: id ?? 'global', emotes: {} },
    readSet: () => (++attempt === 1 ? first.promise : second.promise),
  })

  try {
    await flushPromises()
    const retired = feed('pond')
    retired(line('old'))
    await open('pond')
    await app.get('nav [aria-label="Open pond chat"]').trigger('contextmenu')
    await app.get('[role="menu"] .leave-channel').trigger('click')
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('pond')
    await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
    await flushPromises()
    feed('pond')(line('current'))
    retired(line('late'))
    first.finish({ '4House': art('retired') })
    await flushPromises()
    expect(app.findAll('[data-message-id]')).toHaveLength(1)
    expect(app.get('[data-message-id="current"] p').text()).toBe('4House  Later')
    second.finish({ '4House': art('current') })
    await settleChat()
    expect(app.get('[data-message-id="current"] img').attributes('src')).toBe(art('current').src)
  } finally {
    app.unmount()
  }
})

test('two joined rooms share one standalone set request', async () => {
  const pending = delayed<Record<string, ReturnType<typeof art>>>()
  const readSet = vi.fn(() => pending.promise)
  const { app, open, feed } = openDesktop({
    lookup: (id) =>
      id ? { kind: 'bound', setId: 'shared' } : { kind: 'ready', setId: 'global', emotes: {} },
    readSet,
  })

  try {
    await flushPromises()
    expect(readSet.mock.calls).toHaveLength(1)
    feed('pond')(line('one'))
    feed('fern')(line('two'))
    pending.finish({ '4House': art('shared') })
    await flushPromises()
    for (const login of ['pond', 'fern']) {
      await open(login)
      expect(app.get('ol li p img').attributes('src')).toBe(art('shared').src)
    }
  } finally {
    app.unmount()
  }
})

test('rooms resume staggered polling after a shared provider cooldown', async () => {
  vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
  const retryAt = Date.now() + 2 * period
  let limited = false
  const reads = vi.fn((_id?: string) => {
    if (limited) throw { retryAt }

    return {}
  })
  const { app } = openDesktop({ emotes: reads })

  try {
    await flushPromises()
    limited = true
    await vi.advanceTimersByTimeAsync(period + 60_000)
    limited = false
    await vi.advanceTimersByTimeAsync(retryAt - Date.now())
    reads.mockClear()
    await vi.advanceTimersByTimeAsync(period)
    expect(reads.mock.calls).toEqual([['51']])
    await vi.advanceTimersByTimeAsync(60_000)
    expect(reads.mock.calls).toEqual([['51'], ['72'], [undefined]])
  } finally {
    app.unmount()
    vi.useRealTimers()
  }
})

test('a third room can share a pending set still in use after another room leaves', async () => {
  const pending = delayed<{ '4House': ReturnType<typeof art> }>()
  const readSet = vi
    .fn(async () => ({ '4House': art('rejoined') }))
    .mockReturnValueOnce(pending.promise)
  invokeCommand.mockReset().mockImplementation(async (command, args) => {
    if (command === 'get_better_ttv_emotes' || command === 'get_franker_face_z_emotes') return {}
    if (command === 'get_seven_tv_set') return readSet()
    if (args && 'broadcasterId' in args && args.broadcasterId)
      return { kind: 'bound', setId: 'shared' }

    return { kind: 'ready', setId: 'global', emotes: {} }
  })
  const catalogues = createRoomEmotes()
  try {
    catalogues.join(pond)
    const fern = catalogues.join({ ...pond, id: '72', membershipId: 'fern' })
    await flushPromises()
    catalogues.leave(pond.membershipId)
    const reed = catalogues.join({ ...pond, id: '80', membershipId: 'reed' })
    await flushPromises()
    expect(readSet).toHaveBeenCalledTimes(1)
    const rejoined = catalogues.join({ ...pond, membershipId: 'rejoined' })
    expect((await rejoined.initial())('4House')).toEqual(art('rejoined'))
    expect(readSet).toHaveBeenCalledTimes(2)
    pending.finish({ '4House': art('shared') })
    for (const room of [fern, reed]) expect((await room.initial())('4House')).toEqual(art('shared'))
  } finally {
    catalogues.close()
  }
})
