import { draftField } from '../chat/draftField.fixture'
import { Channel, invoke } from '@tauri-apps/api/core'
import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import App from '../../App.vue'
import type { AccountStatus } from '../account/useTwitchAccount'
import type { ChatUpdate } from '../chat/conversation'
import type { JoinedChannel } from './useJoinedChannels'

vi.mock('@tauri-apps/api/core', () => ({
  isTauri: () => true,
  invoke: vi.fn(),
  Channel: class {
    constructor(readonly onmessage: (event: unknown) => void) {}
  },
}))

const pond: JoinedChannel = {
  id: '19',
  membershipId: 'first',
  keepConnection: true,
  login: 'pond',
  displayName: 'River Pond',
  avatarUrl: '',
}
const fern: JoinedChannel = {
  id: '20',
  membershipId: 'second',
  keepConnection: true,
  login: 'fern',
  displayName: 'Fern',
  avatarUrl: '',
}

type GuestUpdate = ChatUpdate | { kind: 'channel-resolved'; channel: JoinedChannel }

test('a draft in a saved chat stays on screen when startup confirms the viewer is signed out', async () => {
  let account!: Channel<AccountStatus>
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command, args) => {
      if (command === 'list_joined_channels') return [pond]
      if (
        command === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      )
        account = args.onChange
    })
  const app = mount(App)

  try {
    await flushPromises()
    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    await draftField(app).fill('waiting for chat')
    expect(invoke).not.toHaveBeenCalledWith('open_guest_channel', expect.anything())
    account.onmessage({ kind: 'signed-out' })
    await flushPromises()

    expect(app.get('main').attributes('aria-label')).toBe('#pond')
    expect(draftField(app).text).toBe('waiting for chat')
    expect(
      vi.mocked(invoke).mock.calls.filter(([command]) => command === 'open_guest_channel'),
    ).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test('opening a renamed guest room keeps the original draft and retires the previous reader', async () => {
  const renamed = { ...pond, login: 'new_pond' }
  let saved = pond
  let feed!: Channel<{ channel: string; update: GuestUpdate }>
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command, args) => {
      if (command === 'list_joined_channels') return [saved]
      if (
        command === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      )
        args.onChange.onmessage({ kind: 'signed-out' })
      if (
        command === 'open_guest_channel' &&
        args &&
        'onUpdate' in args &&
        args.onUpdate instanceof Channel
      )
        feed = args.onUpdate
    })

  const app = mount(App)

  try {
    await flushPromises()
    feed.onmessage({ channel: pond.login, update: { kind: 'channel-resolved', channel: pond } })
    feed.onmessage({ channel: pond.login, update: { kind: 'joined' } })
    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    await draftField(app).fill('remember this draft')
    await app.get('nav [aria-label="Open Home"]').trigger('click')
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('input[aria-label="Twitch channel login"]').setValue(renamed.login)
    await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
    saved = renamed
    feed.onmessage({
      channel: renamed.login,
      update: { kind: 'channel-resolved', channel: renamed },
    })
    feed.onmessage({ channel: renamed.login, update: { kind: 'joined' } })
    await flushPromises()

    expect(app.get('main').attributes('aria-label')).toBe('#new_pond')
    expect(draftField(app).text).toBe('remember this draft')
    expect(app.findAll('nav [aria-label$=" chat"]')).toHaveLength(1)
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'close_channel')).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test('restored guest chats receive their own messages and background deletions while Send stays disabled', async () => {
  const feeds = new Map<string, Channel<{ channel: string; update: GuestUpdate }>>()
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command, args) => {
      if (command === 'list_joined_channels') return [pond, fern]

      if (
        command === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      ) {
        args.onChange.onmessage({ kind: 'signed-out' })
      }

      if (
        command === 'open_guest_channel' &&
        args &&
        'onUpdate' in args &&
        args.onUpdate instanceof Channel &&
        typeof args.login === 'string'
      ) {
        feeds.set(args.login, args.onUpdate)
      }
    })

  const app = mount(App)

  function deliver(channel: string, update: GuestUpdate) {
    const feed = feeds.get(channel)

    if (!feed) throw new Error(`No guest reader for ${channel}`)

    feed.onmessage({ channel, update })
  }

  try {
    await flushPromises()
    expect([...feeds.keys()].sort()).toEqual(['fern', 'pond'])
    for (const saved of [pond, fern]) {
      deliver(saved.login, { kind: 'channel-resolved', channel: saved })
      deliver(saved.login, { kind: 'joined' })
    }

    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    await draftField(app).fill('a draft')
    await app.get('nav [aria-label="Open fern chat"]').trigger('click')
    const message = {
      kind: 'message',
      id: 'a',
      senderId: '1',
      senderName: 'Frog',
      text: 'Across the pond',
      timestamp: '2026-11-28T18:15:55Z',
    } as const
    deliver('pond', message)
    deliver('fern', { ...message, id: 'b', text: 'Under the fern' })
    deliver('pond', { kind: 'delete', id: 'a', eventId: 'delete-a' })
    await flushPromises()
    expect(app.find('[data-message-id="a"]').exists()).toBe(false)
    expect(app.get('[data-message-id="b"]').text()).toContain('Under the fern')

    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    expect(app.get('[data-message-id="a"]').text()).toContain('Across the pond')
    expect(app.get('[data-message-id="a"]').attributes('aria-description')).toBe('Deleted message')
    expect(draftField(app).text).toBe('a draft')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()

    deliver('pond', { kind: 'unverified' })
    deliver('pond', { ...message, id: 'wrong-room', text: 'Unverified source' })
    await flushPromises()
    expect(app.get('main [role="status"]').text()).toContain("Couldn't verify this Twitch channel.")
    expect(app.get('[data-message-id="a"]').text()).toContain('Across the pond')
    expect(draftField(app).text).toBe('a draft')
    expect(app.find('[data-message-id="wrong-room"]').exists()).toBe(false)
    expect(app.find('nav [aria-label="Open pond chat"]').exists()).toBe(true)
    expect(
      vi.mocked(invoke).mock.calls.filter(([name]) => name === 'open_guest_channel'),
    ).toHaveLength(2)
  } finally {
    app.unmount()
  }
})

test('an explicit guest join waits for verification and keeps its draft when the viewer signs in', async () => {
  const saved: JoinedChannel[] = []
  let releaseList!: () => void
  const sidebarReady = new Promise<void>((resolve) => {
    releaseList = resolve
  })
  let account!: Channel<AccountStatus>
  let feed!: Channel<{ channel: string; update: GuestUpdate }>

  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command, args) => {
      if (command === 'list_saved_accounts') return []
      if (command === 'list_joined_channels') {
        if (saved.length) await sidebarReady

        return [...saved]
      }

      if (
        command === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      ) {
        account = args.onChange
        account.onmessage({ kind: 'signed-out' })
      }

      if (
        (command === 'open_guest_channel' || command === 'open_channel') &&
        args &&
        'onUpdate' in args &&
        args.onUpdate instanceof Channel
      ) {
        feed = args.onUpdate
      }
    })

  const app = mount(App)
  const before = {
    kind: 'message',
    id: 'early',
    senderId: '1',
    senderName: 'Frog',
    text: 'Too early',
    timestamp: '2026-11-28T18:15:55Z',
  } as const

  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('input[aria-label="Twitch channel login"]').setValue('pond')
    expect(invoke).not.toHaveBeenCalledWith('open_guest_channel', expect.anything())

    await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
    feed.onmessage({ channel: 'pond', update: before })
    await flushPromises()
    expect(app.find('[data-message-id="early"]').exists()).toBe(false)
    expect(app.find('nav [aria-label="Open pond chat"]').exists()).toBe(false)

    saved.push(pond)
    feed.onmessage({ channel: 'pond', update: { kind: 'channel-resolved', channel: pond } })
    feed.onmessage({ channel: 'pond', update: { kind: 'joined' } })
    feed.onmessage({ channel: 'pond', update: { ...before, id: 'verified', text: 'In the pond' } })
    const retired = feed
    await flushPromises()
    await draftField(app).fill('hello after sign-in')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
    await app.get('[aria-label="Send message"]').trigger('click')
    expect(invoke).not.toHaveBeenCalledWith('send_chat_message', expect.anything())

    expect(app.get('.toast').text()).toContain('Sign in to send')
    await app.get('[aria-label="Open Account"]').trigger('click')
    await app.get('.account-menu button').trigger('click')
    await flushPromises()
    expect(app.get('[role="dialog"]').text()).toContain('Copy sign-in link')

    account.onmessage({ kind: 'signed-in', viewer: { id: '42', login: 'riverfern' } })
    await flushPromises()
    expect(invoke).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({ broadcasterId: pond.id, viewerId: '42' }),
    )
    await app.get('[aria-label="Close Twitch accounts"]').trigger('click')
    releaseList()
    retired.onmessage({ channel: 'pond', update: { ...before, id: 'retired' } })
    feed.onmessage({ channel: 'pond', update: { kind: 'joined' } })
    await flushPromises()
    expect(app.find('[role="dialog"]').exists()).toBe(false)
    expect(app.find('[data-message-id="retired"]').exists()).toBe(false)
    expect(app.get('[data-message-id="verified"]').text()).toContain('In the pond')
    expect(draftField(app).text).toBe('hello after sign-in')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeUndefined()

    account.onmessage({ kind: 'reauthorization-required' })
    await flushPromises()
    expect(
      vi.mocked(invoke).mock.calls.filter(([name]) => name === 'open_guest_channel'),
    ).toHaveLength(1)
  } finally {
    releaseList()
    app.unmount()
  }
})
