import { settleChat } from './settleChat.fixture'
import { draftField } from './draftField.fixture'
import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import { h, nextTick, shallowRef } from 'vue'
import LiveChat from './LiveChat.vue'
import { createConversation, type ChatUpdate, type SendOutcome } from './conversation'
import { historyLimit } from './history'

function message(id: string, text: string, senderId = 'viewer') {
  return {
    kind: 'message',
    id,
    text,
    senderId,
    senderName: senderId === 'viewer' ? 'PondKeeper' : 'SnailRacer',
    timestamp: '2026-11-28T18:00:00Z',
  } satisfies ChatUpdate
}

test.each(['while joining', 'before', 'after'] as const)(
  'a first-message marker arriving %s the live message highlights the same row',
  async (order) => {
    const room = createConversation('pond', vi.fn())
    const view = mount(LiveChat, { props: { conversation: room } })
    const marker = { kind: 'message-highlight', id: 'first', highlight: 'first-message' } as const
    if (order === 'while joining') room.receive(marker)
    room.receive({ kind: 'joined' })
    if (order === 'before') room.receive(marker)
    room.receive(message('first', 'hello', 'other'))
    room.markRead()
    if (order === 'after') room.receive(marker)
    await settleChat()

    expect(view.findAll('ol li')).toHaveLength(1)
    expect(view.get('ol li').classes()).toContain('first-message')
    expect(view.get('ol li').attributes('aria-description')).toBe('First message in this channel')
    expect(room.status).toBe('joined')
    expect(room.unread).toBe(false)
    view.unmount()
  },
)

test('a quiet channel joins before speech and displays distinct messages by Twitch ID', async () => {
  const room = createConversation('fern', vi.fn())
  const view = mount(LiveChat, { props: { conversation: room } })

  room.receive({ kind: 'joined' })
  await nextTick()

  expect(view.get('main').attributes('aria-label')).toBe('#fern')
  expect(view.find('.channel-heading').exists()).toBe(false)
  expect(view.findAll('ol li')).toHaveLength(0)

  room.receive(message('1', 'hello', 'other'))
  room.receive(message('1', 'hello', 'other'))
  room.receive(message('2', 'hello', 'other'))
  await nextTick()

  expect(view.findAll('ol li')).toHaveLength(2)
  expect(view.get('ol li').text()).toContain('SnailRacer')
  expect(view.get('ol li p').text()).toBe('hello')

  view.unmount()
})

test('mention suggestions follow the retained senders and their latest Twitch login in one room', () => {
  const room = createConversation('pond')
  room.receive({ kind: 'joined' })

  for (const [index, login] of [
    'river_a',
    'river_b',
    'river_c',
    'river_d',
    'river_e',
    'river_f',
  ].entries()) {
    room.receive({ ...message(String(index), 'hello', String(index)), senderLogin: login })
  }

  room.receive({ ...message('rename', 'again', '0'), senderLogin: 'new_login' })
  room.receive({ ...message('other', 'hello', '7'), senderName: 'Only a display name' })
  expect(room.suggestMentions('')).toEqual([
    'new_login',
    'river_f',
    'river_e',
    'river_d',
    'river_c',
  ])
  expect(room.suggestMentions('RIVER_A')).toEqual([])
  expect(room.suggestMentions('RIVER_B')).toEqual(['river_b'])

  room.receive({ kind: 'clear', eventId: 'clear', timestamp: '2026-11-29T00:00:00Z' })
  expect(room.suggestMentions('')).toEqual([])
})

test('a guest can keep a draft and open Twitch sign-in from the chat toast', async () => {
  const room = createConversation('fern')
  const view = mount(LiveChat, { props: { conversation: room } })

  room.receive({ kind: 'joined' })
  room.receive(message('first', 'welcome', 'other'))
  await nextTick()
  await draftField(view).fill('I will send this later')

  expect(view.get('ol li p').text()).toBe('welcome')
  expect(view.get('button[aria-label="Send message"]').attributes('disabled')).toBeDefined()
  const signIn = view
    .get('.toast')
    .findAll('button')
    .find((button) => button.text() === 'Sign in to send')
  expect(signIn).toBeDefined()
  await signIn!.trigger('click')
  expect(view.emitted('account')).toHaveLength(1)
  expect(room.draft).toBe('I will send this later')
  view.unmount()
})

function pendingSend() {
  let answer!: (outcome: SendOutcome) => void
  const send = vi.fn(
    (_text: string) =>
      new Promise<SendOutcome>((resolve) => {
        answer = resolve
      }),
  )
  const room = createConversation('fern', send)
  room.receive({ kind: 'joined' })

  const view = mount(LiveChat, { props: { conversation: room } })
  const draft = draftField(view)
  const submit = view.get('button[aria-label="Send message"]')

  return { room, view, draft, submit, send, answer: (outcome: SendOutcome) => answer(outcome) }
}

test('a hold repeats the original reply only after confirmation and stops across edits or account changes', async () => {
  const { room, view, send, answer } = pendingSend()
  room.editDraft('here')
  room.setReply(message('parent', 'where?'))
  const repeat = room.prepareSend()!
  const first = repeat('repeat')
  expect(await repeat('repeat')).toBe(false)
  answer({ ...message('receipt', 'here'), kind: 'accepted' })
  expect(await first).toBe(true)
  expect(room.draft).toBe('here')
  expect(room.replyParent?.id).toBe('parent')

  const second = repeat('repeat')
  answer({ kind: 'unknown' })
  expect(await second).toBe(false)
  expect(room.draft).toBe('here')

  room.editDraft('edited')
  expect(await repeat('repeat')).toBe(false)
  const edited = room.prepareSend()!
  room.setReply()
  expect(await edited('repeat')).toBe(false)
  const beforeSignOut = room.prepareSend()!
  room.disconnect()
  const nextAccount = vi.fn()
  room.connect(nextAccount)
  room.receive({ kind: 'joined' })
  expect(await beforeSignOut('once')).toBe(false)
  expect(await beforeSignOut('repeat')).toBe(false)
  expect(nextAccount).not.toHaveBeenCalled()
  expect(send).toHaveBeenCalledTimes(2)
  view.unmount()
})

test.each(['release', 'blur', 'denial'])('a delayed hold stops after %s', async (stop) => {
  const { room, view, draft, send, answer } = pendingSend()
  await draft.fill('keep this')
  vi.useFakeTimers()
  try {
    const field = view.get('[role="textbox"]')
    await field.trigger('keydown', { key: 'Enter', ctrlKey: true })
    await vi.advanceTimersByTimeAsync(5000)
    expect(send).toHaveBeenCalledTimes(1)

    if (stop === 'release') window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter' }))
    if (stop === 'blur') window.dispatchEvent(new Event('blur'))
    answer(
      stop === 'denial'
        ? { kind: 'held', reason: 'Held by moderation' }
        : { ...message('receipt', 'keep this'), kind: 'accepted' },
    )

    await vi.advanceTimersByTimeAsync(5000)
    expect(send).toHaveBeenCalledTimes(1)
    expect(room.draft).toBe('keep this')
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})

test.each(['echo first', 'confirmation first'])(
  '%s shows an accepted send once and keeps newer edits',
  async (order) => {
    const { room, view, draft, submit, send, answer } = pendingSend()
    await draft.fill('hello')
    await submit.trigger('click')
    expect(draft.text).toBe('')
    await submit.trigger('click')
    await draft.fill('another draft')

    const delivery = message('1', 'hello')
    const echo = { ...delivery, senderColor: '#ff8800', badges: ['vip/1'] }
    const confirmation = { ...delivery, kind: 'accepted', senderName: 'pondkeeper' } as const

    if (order === 'echo first') room.receive(echo)
    answer(confirmation)
    await flushPromises()
    room.receive(echo)
    await settleChat()

    expect(send.mock.calls).toEqual([['hello', undefined, 'once']])
    expect(view.findAll('ol li')).toHaveLength(1)
    expect(view.get('ol li').text()).toContain('PondKeeper')
    expect(view.get('.chat-badge').text()).toBe('VIP')
    expect(view.get('strong').element.style.getPropertyValue('--twitch-sender-color')).toBe(
      echo.senderColor,
    )
    expect(draft.text).toBe('another draft')

    await draft.fill('hello')
    await submit.trigger('click')
    answer({ ...confirmation, id: '2' })
    await settleChat()

    expect(view.findAll('ol li')).toHaveLength(2)
    expect(draft.text).toBe('')
    view.unmount()
  },
)

test.each(['twitch', 'kick'] as const)(
  'a later %s send starts with the viewer color before its echo arrives',
  async (platform) => {
    const { room, view, draft, submit, answer } = pendingSend()
    await view.setProps({
      access: {
        kind: 'viewer',
        platform,
        viewerId: 'viewer',
        viewerLogin: 'pondkeeper',
        generation: 1,
      },
    })
    room.setView('latest')
    room.receive({ ...message('earlier', 'first message'), senderColor: '#ff8800' })
    await settleChat()

    await draft.fill('another message')
    await submit.trigger('click')
    answer({ ...message('next', 'another message'), kind: 'accepted' })
    await settleChat()

    expect(
      view
        .get<HTMLElement>('[data-message-id="next"] strong')
        .element.style.getPropertyValue('--twitch-sender-color'),
    ).toBe('#ff8800')
    if (platform === 'kick')
      expect(view.get('[data-message-id="next"]').attributes('aria-hidden')).toBeUndefined()
    view.unmount()
  },
)

test.each(['echo', 'missing echo'] as const)(
  'a first Kick send waits for its color with a bounded fallback (%s)',
  async (delivery) => {
    vi.useFakeTimers()
    const receipt = { ...message('first', 'hello'), kind: 'accepted' } as const
    const room = createConversation('pond', async () => receipt)
    room.receive({ kind: 'joined' })
    room.setView('latest')
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: {
          kind: 'viewer',
          platform: 'kick',
          viewerId: 'viewer',
          viewerLogin: 'pondkeeper',
          generation: 1,
        },
      },
    })
    try {
      room.editDraft('hello')
      await room.prepareSend()!('once')
      await settleChat()
      await vi.advanceTimersByTimeAsync(3500)
      expect(view.get('[data-message-id="first"]').attributes('aria-hidden')).toBe('true')

      if (delivery === 'echo') {
        room.receive({ ...message('first', 'hello'), senderColor: '#ff8800' })
        await settleChat()
        expect(
          view
            .get<HTMLElement>('[data-message-id="first"] strong')
            .element.style.getPropertyValue('--twitch-sender-color'),
        ).toBe('#ff8800')
      } else await vi.advanceTimersByTimeAsync(3000)

      expect(view.get('[data-message-id="first"]').attributes('aria-hidden')).toBeUndefined()
      expect(view.get('[data-message-id="first"] p').text()).toBe('hello')
    } finally {
      view.unmount()
      vi.useRealTimers()
    }
  },
)

test('a rejected reply keeps its parent and a late receipt preserves a newly selected parent', async () => {
  const { room, view, draft, submit, send, answer } = pendingSend()
  room.receive(message('first', 'How is the pond?', 'other'))
  room.receive(message('second', 'Is it quiet?', 'other'))
  await draft.fill('Very quiet')
  await view.get('[data-message-id="first"] [data-tooltip="Reply"]').trigger('click')
  await submit.trigger('click')
  answer({ kind: 'rejected', reason: 'This reply was declined.' })
  await flushPromises()

  expect(room.replyParent?.id).toBe('first')
  expect(draft.text).toBe('Very quiet')
  await submit.trigger('click')
  await view.get('[data-message-id="second"] [data-tooltip="Reply"]').trigger('click')
  await draft.fill('A new reply')
  answer({ ...message('sent', 'Very quiet'), kind: 'accepted' })
  await settleChat()

  expect(send.mock.calls).toEqual([
    ['Very quiet', 'first', 'once'],
    ['Very quiet', 'first', 'once'],
  ])
  expect(room.replyParent?.id).toBe('second')
  expect(draft.text).toBe('A new reply')
  expect(
    view.get('[data-message-id="sent"]').get('[data-tooltip="How is the pond?"]').text(),
  ).toContain('Replying to SnailRacer')
  view.unmount()
})

test('an explicitly banned viewer sees the restriction in a toast and stops receiving', async () => {
  const { room, view, draft, submit, send, answer } = pendingSend()
  await draft.fill('still typing')
  await submit.trigger('click')
  room.receive({ kind: 'banned' })
  room.receive({ kind: 'joined' })
  room.receive(message('late', 'stale chat'))
  answer({
    kind: 'accepted',
    id: 'sent',
    text: 'still typing',
    senderId: 'viewer',
    senderName: 'PondKeeper',
  })
  await flushPromises()

  expect(view.get('.toast').text()).toMatch(/banned/i)
  expect(draft.readOnly).toBe(true)
  expect(submit.attributes('disabled')).toBeDefined()
  expect(view.findAll('ol li')).toHaveLength(0)
  expect(send).toHaveBeenCalledTimes(1)
  view.unmount()
})

test("the toast shows Twitch's ban reason when the room event arrives before the send receipt", async () => {
  const { room, view, draft, submit, answer } = pendingSend()
  await draft.fill('hello')
  await submit.trigger('click')
  room.receive({ kind: 'banned' })
  const reason = 'You are permanently banned from talking in river_pond.'
  answer({ kind: 'banned', reason })
  await flushPromises()

  expect(view.get('.toast').text()).toContain(reason)
  expect(draft.readOnly).toBe(true)
  expect(submit.attributes('disabled')).toBeDefined()
  view.unmount()
})

test.each([
  ['not-found', 'Channel not found'],
  ['inaccessible', 'inaccessible'],
] as const)('reports %s without claiming a ban', async (kind, reason) => {
  const room = createConversation('fern', vi.fn())
  const view = mount(LiveChat, { props: { conversation: room } })
  room.receive({ kind })
  await nextTick()

  expect(view.text()).toContain(reason)
  expect(draftField(view).text).not.toMatch(/banned/i)
  expect(view.get('button[aria-label="Send message"]').attributes('disabled')).toBeDefined()
  view.unmount()
})

test('an HTTP send restriction preserves drafts and incoming chat; held text appears only upon delivery', async () => {
  const { room, view, draft, submit, send, answer } = pendingSend()
  await draft.fill('hello')
  await submit.trigger('click')
  expect(draft.text).toBe('')
  answer({ kind: 'rejected', reason: 'Subscribers may send here.' })
  await flushPromises()
  room.receive(message('other', 'good evening', 'other'))
  await nextTick()

  expect(draft.text).toBe('hello')
  expect(view.get('.toast').text()).toContain('Subscribers may send here.')
  expect(view.get('ol li p').text()).toBe('good evening')

  await submit.trigger('click')
  answer({ kind: 'held', reason: 'Held by AutoMod.' })
  await flushPromises()

  expect(view.findAll('ol li')).toHaveLength(1)
  expect(draft.text).toBe('hello')

  room.receive(message('held', 'hello'))
  await settleChat()
  expect(view.findAll('ol li')).toHaveLength(2)

  await submit.trigger('click')
  answer({ kind: 'unknown' })
  await flushPromises()
  room.receive({ kind: 'joined' })
  await nextTick()

  expect(draft.text).toBe('hello')
  expect(send).toHaveBeenCalledTimes(3)
  expect(view.findAll('ol li')).toHaveLength(2)

  await submit.trigger('click')
  answer({ kind: 'banned', reason: 'You are banned from this channel.' })
  await flushPromises()

  expect(view.get('.toast').text()).toMatch(/banned/i)
  expect(submit.attributes('disabled')).toBeDefined()
  view.unmount()
})

test('keeps a deleted row in place through a late confirmation and applies sender and room clears', async () => {
  const { room, view, draft, submit, answer } = pendingSend()
  await draft.fill('removed')
  await submit.trigger('click')
  room.receive(message('mine', 'removed'))
  room.receive(message('other-1', 'past', 'other'))
  await nextTick()

  const original = view.get('[data-message-id="mine"]').element
  room.receive({ kind: 'delete', eventId: 'del', id: 'mine' })
  const senderClear = {
    kind: 'clear-sender',
    eventId: 'sender',
    senderId: 'other',
    timestamp: '2026-11-28T18:00:01Z',
  } as const
  room.receive(senderClear)
  room.receive({ ...message('other-2', 'new', 'other'), timestamp: '2026-11-28T18:00:02Z' })
  room.receive(senderClear)
  answer({ ...message('mine', 'removed'), kind: 'accepted' })
  await settleChat()

  expect(view.findAll('ol li p').map((row) => row.text())).toEqual(['removed', 'past', 'new'])
  expect(view.get('[data-message-id="other-1"]').classes()).toContain('deleted')
  const retained = view.get('[data-message-id="mine"]')

  expect(retained.element).toBe(original)
  expect(retained.classes()).toContain('deleted')
  expect(retained.attributes('aria-description')).toBe('Deleted message')
  expect(retained.get('strong').text()).toBe('PondKeeper')
  expect(view.get('[data-message-id="other-2"]').classes()).not.toContain('deleted')

  await draft.fill('also removed')
  await submit.trigger('click')
  const roomClear = { kind: 'clear', eventId: 'room', timestamp: '2026-11-28T18:00:03Z' } as const
  room.receive(roomClear)
  room.receive({ ...message('other-3', 'after clear', 'other'), timestamp: '2026-11-28T18:00:04Z' })
  room.receive(roomClear)
  answer({ ...message('mine-2', 'also removed'), kind: 'accepted' })
  await settleChat()

  expect(view.findAll('ol li p').map((row) => row.text())).toEqual(['after clear'])
  expect(draft.text).toBe('')
  view.unmount()
})

test.each([
  { kind: 'clear', eventId: 'room' },
  { kind: 'clear-sender', eventId: 'sender', senderId: 'viewer' },
] as const)('a late echo cannot resurrect a send suppressed by $kind', async (clear) => {
  const { room, view, draft, submit, answer } = pendingSend()
  await draft.fill('removed')
  await submit.trigger('click')
  room.receive({ ...clear, timestamp: '2026-11-28T18:00:01Z' })
  answer({ ...message('mine', 'removed'), kind: 'accepted' })
  await flushPromises()

  room.receive(message('mine', 'removed'))
  room.receive({ ...message('new', 'after the clear'), timestamp: '2026-11-28T18:00:02Z' })
  await nextTick()

  expect(view.findAll('ol li p').map((row) => row.text())).toEqual(['after the clear'])
  view.unmount()
})

test.each([true, false])(
  'pairs moderation from both Twitch feeds with IRC first: %s',
  async (ircFirst) => {
    const { room, view } = pendingSend()
    room.receive(message('timed-out', 'Still readable', 'other'))
    const irc = {
      kind: 'clear-sender',
      eventId: 'irc',
      senderId: 'other',
      timestamp: '2026-11-28T18:00:01.100Z',
      notice: { text: 'pond has been timed out for 10s.', exact: true },
    } as const
    const eventSub = {
      ...irc,
      eventId: 'eventsub',
      timestamp: '2026-11-28T18:00:01.200Z',
      notice: { text: 'pond has been timed out or banned.', exact: false },
    }
    for (const event of ircFirst ? [irc, eventSub, eventSub] : [eventSub, irc, irc])
      room.receive(event)
    await settleChat()

    expect(view.get('[data-message-id="timed-out"]').classes()).toContain('deleted')
    expect(view.findAll('.system-message span').map((line) => line.text())).toEqual([
      'pond has been timed out for 10s.',
    ])
    view.unmount()
  },
)

test.each(['clear', 'clear-sender'] as const)(
  '%s follows Twitch event time across out-of-order delivery',
  async (kind) => {
    const { room, view } = pendingSend()
    const before = '2026-11-28T18:00:00.000000107Z'
    const after = '2026-11-28T18:00:00.000000109Z'
    const clear = {
      kind,
      senderId: 'other',
      eventId: 'm1',
      timestamp: '2026-11-28T18:00:00.000000108Z',
    }

    room.receive({ ...message('older', 'remove this', 'other'), timestamp: before })
    room.receive({ ...message('newer', 'keep this', 'other'), timestamp: after })
    room.receive(clear)
    room.receive({ ...message('late', 'late old event', 'other'), timestamp: before })
    room.receive({ ...message('fresh', 'fresh event', 'other'), timestamp: after })
    room.receive({ ...message('visitor', 'second sender', 'visitor'), timestamp: before })
    await nextTick()

    const expected = ['keep this', 'fresh event']
    if (kind === 'clear-sender') {
      expected.unshift('remove this')
      expected.push('second sender')
      expect(view.get('[data-message-id="older"]').classes()).toContain('deleted')
    }

    expect(view.findAll('ol li p').map((row) => row.text())).toEqual(expected)
    view.unmount()
  },
)

test('the live composer offers both emotes and the notepad', () => {
  const { view } = pendingSend()
  const notepad = view.get('button[aria-label="Open notepad"]')

  expect(view.get('button[aria-label="Open emotes"]').attributes('disabled')).toBeUndefined()
  expect(notepad.attributes('disabled')).toBeUndefined()

  view.unmount()
})

function readerScroll(view: HTMLElement, top: number) {
  view.dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: top - view.scrollTop }))
  view.scrollTop = top
}

function mockTimelineLayout() {
  // JSDOM has no layout. Model WebView's integer scroll offsets over fractional-height rows.
  const rowHeight = 24.5
  const offsets = new WeakMap<HTMLDivElement, number>()
  vi.spyOn(HTMLDivElement.prototype, 'clientHeight', 'get').mockReturnValue(60)
  vi.spyOn(HTMLDivElement.prototype, 'scrollHeight', 'get').mockImplementation(function (
    this: HTMLDivElement,
  ) {
    return Math.max(
      this.clientHeight,
      Math.ceil((this.querySelector('ol')?.childElementCount ?? 0) * rowHeight),
    )
  })
  vi.spyOn(HTMLDivElement.prototype, 'scrollTop', 'get').mockImplementation(function (
    this: HTMLDivElement,
  ) {
    return offsets.get(this) ?? 0
  })
  vi.spyOn(HTMLDivElement.prototype, 'scrollTop', 'set').mockImplementation(function (
    this: HTMLDivElement,
    value: number,
  ) {
    offsets.set(
      this,
      Math.round(Math.max(0, Math.min(value, this.scrollHeight - this.clientHeight))),
    )
  })
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (
    this: HTMLElement,
  ) {
    const list = this.parentElement

    if (this instanceof HTMLOListElement) {
      const viewport = this.closest<HTMLElement>('.timeline')!
      const inset = parseFloat(viewport.style.getPropertyValue('--reading-inset')) || 0
      return new DOMRect(0, -viewport.scrollTop - inset, 200, this.childElementCount * rowHeight)
    }
    if (!(list instanceof HTMLOListElement)) return new DOMRect(0, 0, 200, 60)

    const index = Array.from(list.children).indexOf(this)

    const viewport = list.closest<HTMLElement>('.timeline')!
    const inset = parseFloat(viewport.style.getPropertyValue('--reading-inset')) || 0
    return new DOMRect(0, index * rowHeight - viewport.scrollTop - inset, 200, rowHeight)
  })
}

test('leaving before the scroll event preserves the reading position, and a fresh join follows the bottom', async () => {
  mockTimelineLayout()
  const room = createConversation('fern', vi.fn())
  room.receive({ kind: 'joined' })
  for (let i = 0; i < 10; i++) room.receive(message(String(i), String(i)))

  const active = shallowRef<typeof room | undefined>(room)
  const view = mount(
    () => (active.value ? h(LiveChat, { conversation: active.value }) : h('main')),
    {
      attachTo: document.body,
    },
  )

  try {
    readerScroll(view.get<HTMLDivElement>('.timeline').element, 31)
    const readingTop = () => view.get('[data-message-id="1"]').element.getBoundingClientRect().top
    const originalTop = readingTop()
    active.value = undefined
    await nextTick()
    room.receive(message('new', 'while away'))

    active.value = room
    await nextTick()
    expect(readingTop()).toBe(originalTop)

    const rejoined = createConversation('fern', vi.fn())
    rejoined.receive({ kind: 'joined' })
    for (let i = 0; i < 6; i++) rejoined.receive(message(String(i), String(i)))

    active.value = rejoined
    await nextTick()
    const rejoinedList = view.get<HTMLDivElement>('.timeline').element
    expect(rejoinedList.scrollTop).toBe(rejoinedList.scrollHeight - rejoinedList.clientHeight)

    readerScroll(view.get<HTMLDivElement>('.timeline').element, 19)
    await view.get<HTMLDivElement>('.timeline').trigger('scroll')
    active.value = room
    await nextTick()
    expect(readingTop()).toBe(originalTop)
  } finally {
    view.unmount()
    vi.restoreAllMocks()
  }
})

test('follows the bottom and retains a partly visible row until returning to live chat', async () => {
  mockTimelineLayout()
  const room = createConversation('fern', vi.fn())
  const view = mount(LiveChat, { attachTo: document.body, props: { conversation: room } })
  const list = view.get<HTMLDivElement>('.timeline').element

  try {
    room.receive({ kind: 'joined' })
    for (let i = 0; i < 4; i++) room.receive(message(String(i), String(i)))
    await nextTick()

    expect(list.scrollTop).toBe(list.scrollHeight - list.clientHeight)
    readerScroll(list, 28)
    await view.get<HTMLDivElement>('.timeline').trigger('scroll')

    for (let i = 4; i < historyLimit; i++) room.receive(message(String(i), String(i)))
    await settleChat()
    expect(list.scrollTop).toBe(28)

    readerScroll(list, 227)
    await view.get<HTMLDivElement>('.timeline').trigger('scroll')

    const reading = view.get('[data-message-id="9"]').element
    const offset = reading.getBoundingClientRect().top

    for (let i = 0; i < 9; i++) {
      room.receive(message(`next-${i}`, 'next'))
      await nextTick()
      await view.get<HTMLDivElement>('.timeline').trigger('scroll')

      expect(reading.getBoundingClientRect().top).toBe(offset)
    }

    room.receive(message('last', 'last'))
    await nextTick()
    expect(reading.getBoundingClientRect().top).toBe(offset)
    await view.get('.jump-to-latest').trigger('click')
    await settleChat()
    expect(view.findAll('ol li')).toHaveLength(historyLimit)
    expect(view.get('ol li p').text()).toBe('10')
  } finally {
    view.unmount()
    vi.restoreAllMocks()
  }
})

test('live following compensates the fractional bottom edge when row heights change', async () => {
  mockTimelineLayout()
  const room = createConversation('fern')
  room.receive({ kind: 'joined' })
  for (let i = 0; i < 5; i++) room.receive(message(String(i), String(i)))
  const view = mount(LiveChat, { attachTo: document.body, props: { conversation: room } })

  try {
    expect(view.get('[data-message-id="4"]').element.getBoundingClientRect().bottom).toBe(60)
    room.receive(message('5', 'next'))
    await settleChat()
    expect(view.get('[data-message-id="5"]').element.getBoundingClientRect().bottom).toBe(60)
    expect(room.readingPosition.anchor).toBeUndefined()
  } finally {
    view.unmount()
    vi.restoreAllMocks()
  }
})

test('a viewport clamp without a reader gesture keeps following live chat', async () => {
  mockTimelineLayout()
  const room = createConversation('fern')
  room.receive({ kind: 'joined' })
  for (let i = 0; i < 10; i++) room.receive(message(String(i), String(i)))
  const view = mount(LiveChat, { attachTo: document.body, props: { conversation: room } })
  const list = view.get<HTMLDivElement>('.timeline')

  try {
    list.element.style.height = '80px'
    list.element.style.removeProperty('height')
    list.element.scrollTop -= 20
    await list.trigger('scroll')
    expect(room.readingPosition.anchor).toBeUndefined()
    expect(list.element.scrollTop).toBe(list.element.scrollHeight - list.element.clientHeight)

    readerScroll(list.element, 31)
    await list.trigger('scroll')
    expect(room.readingPosition.anchor).toBeDefined()
    expect(list.element.scrollTop).toBe(31)
  } finally {
    view.unmount()
    vi.restoreAllMocks()
  }
})

test('browser navigation without a timeline gesture becomes the retained reading position', async () => {
  mockTimelineLayout()
  const room = createConversation('fern')
  room.receive({ kind: 'joined' })
  for (let i = 0; i < 10; i++) room.receive(message(String(i), String(i)))
  const view = mount(LiveChat, { attachTo: document.body, props: { conversation: room } })
  const list = view.get<HTMLDivElement>('.timeline')

  try {
    list.element.scrollTop = 31
    await list.trigger('scroll')
    expect(room.readingPosition.anchor?.id).toBe('1')
    const reading = view.get('[data-message-id="1"]').element
    const before = reading.getBoundingClientRect().top
    room.receive(message('next', 'new arrival'))
    await settleChat()
    expect(reading.getBoundingClientRect().top).toBe(before)
  } finally {
    view.unmount()
    vi.restoreAllMocks()
  }
})

test('Jump to latest returns keyboard focus to the timeline and follows later messages', async () => {
  mockTimelineLayout()
  const room = createConversation('fern')
  room.receive({ kind: 'joined' })
  for (let i = 0; i < 10; i++) room.receive(message(String(i), String(i)))

  const view = mount(LiveChat, { attachTo: document.body, props: { conversation: room } })
  const list = view.get<HTMLDivElement>('.timeline')
  const jump = () =>
    view.findAll('button').find((button) => button.attributes('aria-label') === 'Jump to latest')

  try {
    expect(jump()).toBeUndefined()
    readerScroll(list.element, 31)
    await list.trigger('scroll')

    expect(jump()).toBeDefined()
    jump()!.element.focus()
    await jump()!.trigger('click')

    expect(list.element.scrollTop).toBe(list.element.scrollHeight - list.element.clientHeight)
    expect(document.activeElement).toBe(list.element)
    expect(jump()).toBeUndefined()

    room.receive(message('next', 'while following'))
    await settleChat()
    expect(list.element.scrollTop).toBe(list.element.scrollHeight - list.element.clientHeight)
  } finally {
    view.unmount()
    vi.restoreAllMocks()
  }
})

test('follows latest when moderation leaves the current reading row at the bottom', async () => {
  mockTimelineLayout()
  const room = createConversation('fern')
  room.receive({ kind: 'joined' })

  for (let i = 0; i < 10; i++) {
    room.receive({
      ...message(String(i), String(i), i === 9 ? 'visitor' : 'other'),
      timestamp: i === 9 ? '2026-11-28T18:00:02Z' : '2026-11-28T18:00:00Z',
    })
  }

  const view = mount(LiveChat, { attachTo: document.body, props: { conversation: room } })
  const list = view.get<HTMLDivElement>('.timeline')

  try {
    readerScroll(list.element, 31)
    await list.trigger('scroll')
    expect(view.find('[aria-label="Jump to latest"]').exists()).toBe(true)

    room.receive({
      kind: 'clear',
      eventId: 'clear',
      timestamp: '2026-11-28T18:00:01Z',
    })
    await settleChat()

    expect(list.findAll('li')).toHaveLength(1)
    expect(list.get('li').attributes('data-message-id')).toBe('9')
    expect(view.find('[aria-label="Jump to latest"]').exists()).toBe(false)

    for (let i = 10; i < 14; i++) room.receive(message(String(i), String(i), 'visitor'))
    await settleChat()

    expect(list.element.scrollTop).toBe(list.element.scrollHeight - list.element.clientHeight)
  } finally {
    view.unmount()
    vi.restoreAllMocks()
  }
})
