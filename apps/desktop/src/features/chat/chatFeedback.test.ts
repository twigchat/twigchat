import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import LiveChat from './LiveChat.vue'
import { createConversation } from './conversation'
import { draftField } from './draftField.fixture'

test.each(['twitch', 'kick'] as const)(
  '%s send errors appear at the top and can be dismissed',
  async (platform) => {
    const room = createConversation(
      'pond',
      vi.fn(async () => ({ kind: 'rejected' as const, reason: 'Slow mode is active.' })),
    )
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: {
          kind: 'viewer',
          platform,
          viewerId: 'viewer',
          viewerLogin: 'pondkeeper',
          generation: 0,
        },
      },
    })
    await draftField(view).fill('hello pond')
    await view.get('button[aria-label="Send message"]').trigger('click')
    await flushPromises()

    expect(view.find('.compose-feedback').exists()).toBe(false)
    expect(view.get('main > .toast').text()).toContain('Slow mode is active.')
    room.receive({
      kind: 'message',
      id: 'after-error',
      senderId: '8',
      senderName: 'Creek',
      text: 'Public chat keeps going',
      timestamp: '2026-12-11T12:00:00Z',
    })
    expect(room.messages.map((line) => line.text)).toEqual(['Public chat keeps going'])
    await view.get('button[aria-label="Dismiss notification"]').trigger('click')
    expect(view.find('.toast').exists()).toBe(false)
    expect(room.draft).toBe('')
    await draftField(view).fill('')
    expect(view.find('.toast').exists()).toBe(false)
    await draftField(view).fill('hello pond')
    expect(view.find('.toast').exists()).toBe(false)
    await view.get('button[aria-label="Send message"]').trigger('click')
    await flushPromises()
    expect(view.get('main > .toast').text()).toContain('Slow mode is active.')
    view.unmount()
  },
)

test('a banned viewer keeps a read-only draft and sees the restriction in a dismissible toast', async () => {
  const room = createConversation('pond')
  room.editDraft('keep this draft')
  room.receive({ kind: 'banned' })
  const view = mount(LiveChat, { props: { conversation: room } })
  expect(draftField(view).text).toBe('keep this draft')
  expect(draftField(view).readOnly).toBe(true)
  expect(view.get('main > .toast').text()).toMatch(/banned/)
  await view.get('button[aria-label="Dismiss notification"]').trigger('click')
  expect(draftField(view).readOnly).toBe(true)
  view.unmount()
})

test.each(['banned', 'restricted'] as const)(
  'public reading continues after a %s sending restriction without enabling Send',
  async (reason) => {
    const send = vi.fn()
    const room = createConversation('pond', send)
    room.receive({ kind: 'joined' })
    room.editDraft('keep this draft')
    room.receive({ kind: reason === 'banned' ? 'banned' : 'inaccessible' })
    room.receive({ kind: 'read-only', reason })
    room.receive({
      kind: 'message',
      id: 'public',
      senderId: '8',
      senderName: 'Creek',
      text: 'Still reading',
      timestamp: '2026-12-11T12:00:00Z',
    })
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: { kind: 'viewer', viewerId: '42', viewerLogin: 'pondkeeper', generation: 0 },
      },
    })
    await flushPromises()
    expect(room.messages.map((line) => line.text)).toEqual(['Still reading'])
    expect(room.status).toBe('joined')
    expect(draftField(view).text).toBe('keep this draft')
    expect(draftField(view).readOnly).toBe(true)
    expect(view.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
    expect(view.get('.toast').text()).toContain('You can still read chat.')
    expect(view.find('[aria-label="Sign in to send"]').exists()).toBe(false)
    if (reason === 'restricted') expect(view.get('.toast').text()).not.toMatch(/banned/i)
    room.receive({ kind: 'delete', id: 'public', eventId: 'delete-public' })
    expect(room.messages[0]?.deleted).toBe(true)
    expect(room.prepareSend()).toBeUndefined()
    expect(send).not.toHaveBeenCalled()
    room.receive({ kind: 'joined' })
    expect(room.canSend).toBe(false)
    room.receive({ kind: 'inaccessible' })
    await flushPromises()
    expect(draftField(view).readOnly).toBe(true)
    expect(view.get('.toast').text()).toContain("This channel's chat is inaccessible.")
    room.connect(send, { owner: 'new-viewer-session' })
    room.receive({ kind: 'joined' })
    expect(room.canSend).toBe(true)
    view.unmount()
  },
)

test('a pending ban receipt explains the restriction after public reading resumes', async () => {
  let answer!: (result: { kind: 'banned'; reason: string }) => void
  const room = createConversation(
    'pond',
    () =>
      new Promise((resolve) => {
        answer = resolve
      }),
  )
  room.receive({ kind: 'joined' })
  room.editDraft('saved draft')
  const attempt = room.prepareSend()!('once')
  room.receive({ kind: 'banned' })
  room.receive({ kind: 'read-only', reason: 'banned' })
  answer({ kind: 'banned', reason: 'Banned from this channel.' })
  await attempt
  expect(room.draft).toBe('')
  expect(room.notice).toBe('Banned from this channel. You can still read chat.')
  expect(room.status).toBe('joined')
  expect(room.canSend).toBe(false)
})

test('a same-account reconnect protects a restricted draft until an explicit sending retry', async () => {
  const send = vi.fn()
  const room = createConversation('pond', send)
  const retry = vi.fn(async () => {
    room.receive({ kind: 'sending-ready' })
  })
  const permission = { owner: 'twitch:42:1', retry }
  room.connect(send, permission)
  room.receive({ kind: 'joined' })
  room.editDraft('protected draft')
  room.receive({ kind: 'read-only', reason: 'banned' })
  room.disconnect(true)
  room.connect(send, permission)
  room.editDraft('must not overwrite while connecting')
  expect(room.draft).toBe('protected draft')
  expect(room.restricted).toBe(true)
  room.receive({ kind: 'read-only', reason: 'banned' })
  const view = mount(LiveChat, {
    props: {
      conversation: room,
      access: { kind: 'viewer', viewerId: '42', viewerLogin: 'viewer', generation: 1 },
    },
  })
  expect(draftField(view).readOnly).toBe(true)
  await view
    .findAll('button')
    .find((button) => button.text() === 'Retry sending')!
    .trigger('click')
  await flushPromises()
  expect(retry).toHaveBeenCalledTimes(1)
  expect(send).not.toHaveBeenCalled()
  expect(room.draft).toBe('protected draft')
  expect(room.canSend).toBe(true)
  room.receive({ kind: 'read-only', reason: 'banned' })
  room.connect(send, { owner: 'twitch:42:2', retry })
  room.editDraft('new sign-in can edit')
  expect(room.draft).toBe('new sign-in can edit')
  view.unmount()
})

test('a late retry result from a replaced reader cannot overwrite its replacement', async () => {
  let reject!: () => void
  const room = createConversation('pond', vi.fn())
  const oldRetry = () =>
    new Promise<void>((_, fail) => {
      reject = () => fail(new Error('retired reader'))
    })
  room.connect(vi.fn(), { owner: 'same-viewer', retry: oldRetry })
  room.receive({ kind: 'read-only', reason: 'banned' })
  const pending = room.retrySending()
  const nextRetry = vi.fn(async () => {
    room.receive({ kind: 'sending-ready' })
  })
  room.connect(vi.fn(), { owner: 'same-viewer', retry: nextRetry })
  room.receive({ kind: 'read-only', reason: 'banned' })
  reject()
  await pending
  expect(room.notice).toContain('You can still read chat.')
  expect(room.sendingRetryAvailable).toBe(true)
  await room.retrySending()
  expect(nextRetry).toHaveBeenCalledTimes(1)
  expect(room.restricted).toBe(false)
})

test('a verified replacement preserves unrelated feedback from an in-flight send', async () => {
  let answer!: (result: { kind: 'held'; reason: string }) => void
  const send = () => new Promise<{ kind: 'held'; reason: string }>((resolve) => (answer = resolve))
  const room = createConversation('pond', send)
  const permission = { owner: 'same-viewer' }
  room.connect(send, permission)
  room.receive({ kind: 'joined' })
  room.editDraft('saved draft')
  const attempt = room.prepareSend()!('once')
  room.receive({ kind: 'read-only', reason: 'banned' })
  answer({ kind: 'held', reason: 'A moderator is reviewing this message.' })
  await attempt
  room.disconnect(true)
  room.connect(send, permission)
  room.receive({ kind: 'joined' })
  expect(room.draft).toBe('')
  room.editDraft('another message')
  expect(room.canSend).toBe(true)
  expect(room.notice).toBe('A moderator is reviewing this message.')
})
