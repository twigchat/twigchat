import { draftField } from '../chat/draftField.fixture'
import { Channel, invoke } from '@tauri-apps/api/core'
import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import App from '../../App.vue'
import type { AccountUpdate } from '../account/useTwitchAccount'
import type { ChatUpdate, SendOutcome } from '../chat/conversation'
import { settleChat } from '../chat/settleChat.fixture'
import type { ChannelProfile, JoinedChannel } from './useJoinedChannels'

vi.mock('@tauri-apps/api/core', () => ({
  isTauri: () => true,
  invoke: vi.fn(),
  Channel: class {
    constructor(readonly onmessage: (value: unknown) => void) {}
  },
}))

const pond: ChannelProfile = { id: '51', login: 'pond', displayName: 'Pond', avatarUrl: '' }

function desktop(
  saved: JoinedChannel[],
  lookup: (login: string, id?: string) => ChannelProfile | 'unavailable' | 'pending',
  search: (query: string) => ChannelProfile[] = () => [],
  beforeProfileWrite?: Promise<void>,
) {
  let publish: ((update: ChatUpdate) => void) | undefined
  let sendReceipt: ((result: SendOutcome) => void) | undefined
  let account!: Channel<AccountUpdate>

  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command, args) => {
      if (command === 'list_joined_channels') return [...saved]
      if (!args) return
      if (command === 'send_chat_message')
        return new Promise<SendOutcome>((resolve) => {
          sendReceipt = resolve
        })

      if (command === 'observe_account' && 'onChange' in args && args.onChange instanceof Channel) {
        account = args.onChange
        account.onmessage({
          kind: 'signed-in',
          viewer: { id: '42', login: 'viewer' },
          generation: 0,
        })
      }

      if (command === 'search_twitch_channels' && 'query' in args) {
        return search(String(args.query))
      }

      if (command === 'update_joined_channel_profile' && 'membershipId' in args) {
        await beforeProfileWrite
        const index = saved.findIndex((entry) => entry.membershipId === args.membershipId)

        if (index < 0) return null

        saved[index] = {
          ...saved[index],
          ...(args.profile as ChannelProfile),
          membershipId: saved[index].membershipId,
        }

        return saved[index]
      }

      if (command === 'open_channel' && 'onUpdate' in args && args.onUpdate instanceof Channel) {
        const login = String(args.login)
        const onUpdate = args.onUpdate
        publish = (update) => onUpdate.onmessage({ channel: login, update })
        const profile = lookup(
          login,
          typeof args.broadcasterId === 'string' ? args.broadcasterId : undefined,
        )

        if (profile === 'pending') return
        if (profile === 'unavailable') {
          publish({ kind: 'unavailable' })

          return
        }

        const index = saved.findIndex((entry) => entry.id === profile.id)
        const channel = {
          ...saved[index],
          ...profile,
          membershipId: saved[index]?.membershipId ?? 'join-' + profile.id,
        }

        if (index === -1) saved.push(channel)
        else saved[index] = channel

        args.onUpdate.onmessage({ channel: login, update: { kind: 'channel-resolved', channel } })
        args.onUpdate.onmessage({ channel: login, update: { kind: 'joined' } })
      }
    })

  function deliver(update: ChatUpdate) {
    if (!publish) throw new Error('Open a chat before delivering an update.')

    publish(update)
  }

  return {
    app: mount(App),
    deliver,
    finishSend: (result: SendOutcome) => {
      if (!sendReceipt) throw Error('No pending send')
      sendReceipt(result)
    },
    changeAccount: (status: AccountUpdate) => account.onmessage(status),
  }
}

type MountedApp = ReturnType<typeof desktop>['app']

test('a rename preserves a pending receipt and newer draft while replacing the native reader', async () => {
  let profile: ChannelProfile = pond
  const { app, deliver, finishSend } = desktop(
    [],
    () => profile,
    () => [profile],
  )
  try {
    await flushPromises()
    await chooseResult(app, 'Po', 'Pond')
    const first = vi.mocked(invoke).mock.calls.find(([name]) => name === 'open_channel')![1] as {
      selection: string
    }
    await draftField(app).fill('pending before rename')
    await app.get('[aria-label="Send message"]').trigger('click')
    await draftField(app).fill('newer draft')
    profile = { ...pond, login: 'riverbank', displayName: 'Riverbank' }
    await chooseResult(app, 'Ri', 'Riverbank')
    expect(draftField(app).text).toBe('newer draft')
    expect(invoke).not.toHaveBeenCalledWith('close_channel', { selection: first.selection })
    finishSend({
      kind: 'accepted',
      id: 'confirmed',
      senderId: '42',
      senderName: 'Viewer',
      text: 'pending before rename',
    })
    await flushPromises()
    deliver({
      kind: 'message',
      id: 'confirmed',
      senderId: '42',
      senderName: 'Viewer',
      text: 'pending before rename',
      timestamp: '2026-12-11T12:00:00Z',
    })
    await settleChat()
    expect(app.findAll('[data-message-id="confirmed"]')).toHaveLength(1)
    expect(draftField(app).text).toBe('newer draft')
    expect(app.get('main').attributes('aria-label')).toBe('#riverbank')
    expect(invoke).toHaveBeenCalledWith('close_channel', { selection: first.selection })
  } finally {
    app.unmount()
  }
})

async function chooseResult(app: MountedApp, prefix: string, name: string) {
  await app.get('button[aria-label="Search chats"]').trigger('click')
  await app.get('[aria-label="Search chats"][role="dialog"] input').setValue(prefix)
  await vi.waitFor(() =>
    expect(app.get('[aria-label="Search chats"][role="dialog"] li button').text()).toContain(name),
  )
  await app.get('[aria-label="Search chats"][role="dialog"] li button').trigger('click')
  await flushPromises()
}

async function submitExact(app: MountedApp, login: string) {
  await app.get('nav [aria-label="Open Home"]').trigger('click')
  await app.get('button[aria-label="Search chats"]').trigger('click')
  await app.get('[aria-label="Search chats"][role="dialog"] input').setValue(login)
  await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
  await flushPromises()
}

test('signing out while a search result opens keeps its broadcaster ID on the replacement reader', async () => {
  const { app, changeAccount } = desktop(
    [],
    () => 'pending',
    () => [pond],
  )

  try {
    await flushPromises()
    await chooseResult(app, 'Po', 'Pond')
    await draftField(app).fill('for this broadcaster')
    changeAccount({ kind: 'signed-out', generation: 1 })
    await flushPromises()
    expect(invoke).toHaveBeenCalledWith(
      'open_guest_channel',
      expect.objectContaining({
        login: 'pond',
        broadcasterId: '51',
        generation: 1,
      }),
    )
    expect(draftField(app).text).toBe('for this broadcaster')
  } finally {
    app.unmount()
  }
})

test('selecting a search result opens its broadcaster ID and a rename keeps its chat and draft', async () => {
  const kept = { ...pond, keepConnection: true }
  let profile: ChannelProfile = kept
  let finishRefresh!: () => void
  const pending = new Promise<void>((resolve) => {
    finishRefresh = resolve
  })
  const { app, deliver } = desktop(
    [],
    () => profile,
    () => [profile],
    pending,
  )

  try {
    await flushPromises()
    await chooseResult(app, 'Po', 'Pond')
    expect(invoke).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({
        broadcasterId: '51',
        membershipId: undefined,
        login: 'pond',
      }),
    )
    expect(app.get('main').attributes('aria-label')).toBe('#pond')
    await draftField(app).fill('for the same broadcaster')
    await app.get('nav [aria-label="Open Home"]').trigger('click')
    deliver({
      kind: 'message',
      id: 'saved',
      senderId: '8',
      senderName: 'River',
      text: 'Before the rename',
      timestamp: '2026-11-28T12:00:00Z',
    })
    await flushPromises()
    expect(app.get('nav [aria-label="Open pond chat"]').attributes('aria-description')).toBe(
      'Unread messages.',
    )

    profile = { ...pond, login: 'riverbank', displayName: 'Riverbank' }
    await chooseResult(app, 'Ri', 'Riverbank')
    expect(draftField(app).text).toBe('for the same broadcaster')
    expect(app.get('[data-message-id="saved"]').text()).toContain('Before the rename')
    expect(app.get('nav [aria-current="page"]').attributes('aria-description')).toBeUndefined()
    expect(
      vi.mocked(invoke).mock.calls.filter(([command]) => command === 'open_channel'),
    ).toHaveLength(2)
    finishRefresh()
    await flushPromises()
    expect(app.get('main').attributes('aria-label')).toBe('#riverbank')
    expect(invoke).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({ login: 'riverbank', broadcasterId: '51' }),
    )
    deliver({ kind: 'joined' })
    deliver({
      kind: 'message',
      id: 'after-rename',
      senderId: '8',
      senderName: 'River',
      text: 'After the rename',
      timestamp: '2026-11-28T12:01:00Z',
    })
    await flushPromises()
    expect(app.get('[data-message-id="after-rename"]').text()).toContain('After the rename')
    expect(draftField(app).text).toBe('for the same broadcaster')
    expect(app.findAll('nav [aria-label$=" chat"]')).toHaveLength(1)
    expect(app.get('nav [aria-label="Open riverbank chat"]').attributes('aria-current')).toBe(
      'page',
    )
  } finally {
    app.unmount()
  }
})

test('an exact login keeps the draft and access decision with the original broadcaster', async () => {
  let owner = pond
  const { app, deliver } = desktop(
    [{ ...pond, membershipId: 'original', keepConnection: true }],
    (_login, id) => (id === pond.id ? pond : owner),
  )

  try {
    await flushPromises()
    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    await draftField(app).fill('draft for the original broadcaster')
    deliver({ kind: 'inaccessible' })
    await submitExact(app, 'PoNd')
    expect(invoke).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({
        login: 'pond',
        broadcasterId: undefined,
        membershipId: undefined,
      }),
    )
    expect(draftField(app).text).toBe('draft for the original broadcaster')
    expect(app.get('.toast').text()).toContain('inaccessible')

    owner = { ...pond, id: '72', displayName: 'New Pond' }
    await submitExact(app, 'PoNd')
    expect(draftField(app).text).toBe('')
    await draftField(app).fill('draft for the new broadcaster')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeUndefined()
    expect(app.findAll('nav [aria-label$=" chat"]')).toHaveLength(2)
    expect(app.get('nav [aria-current="page"]').attributes('data-tooltip')).toBe('New Pond')
  } finally {
    app.unmount()
  }
})

test('retrying a failed exact lookup restores the draft and messages of the confirmed membership', async () => {
  let available = true
  const { app, deliver } = desktop([{ ...pond, membershipId: 'original' }], () =>
    available ? pond : 'unavailable',
  )

  try {
    await flushPromises()
    await app.get('nav [aria-label="Open pond chat"]').trigger('click')
    deliver({
      kind: 'message',
      id: 'before-outage',
      senderId: '81',
      senderName: 'River',
      text: 'Are you still there?',
      timestamp: '2026-11-28T18:30:00Z',
    })
    await draftField(app).fill('Still here.')

    available = false
    await submitExact(app, 'PoNd')
    expect(app.get('main').text()).toContain("Couldn't open this chat")

    available = true
    await submitExact(app, 'PoNd')
    expect(app.get('main').attributes('aria-label')).toBe('#pond')
    expect(draftField(app).text).toBe('Still here.')
    expect(app.get('[data-message-id="before-outage"]').text()).toContain('Are you still there?')
    expect(app.findAll('nav [aria-label$=" chat"]')).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test('choosing a temporarily unavailable saved result again retries and restores its draft', async () => {
  let available = false
  const { app } = desktop(
    [{ ...pond, membershipId: 'original' }],
    () => (available ? pond : 'unavailable'),
    () => [pond],
  )

  try {
    await flushPromises()
    await chooseResult(app, 'Po', 'Pond')
    expect(app.get('main').text()).toContain("Couldn't open this chat")
    await draftField(app).fill('Keep this draft.')

    available = true
    await app.get('nav [aria-label="Open Home"]').trigger('click')
    await chooseResult(app, 'Po', 'Pond')
    expect(app.get('main').attributes('aria-label')).toBe('#pond')
    expect(draftField(app).text).toBe('Keep this draft.')
    expect(app.findAll('nav [aria-label$=" chat"]')).toHaveLength(1)
  } finally {
    app.unmount()
  }
})
