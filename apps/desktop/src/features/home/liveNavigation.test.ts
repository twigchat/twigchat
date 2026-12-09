import { draftField } from '../chat/draftField.fixture'
import { Channel, invoke } from '@tauri-apps/api/core'
import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import App from '../../App.vue'
import type { AccountStatus } from '../account/useTwitchAccount'
import type { ChatUpdate } from '../chat/conversation'
import recorded from '../../../tests/fixtures/chat.json'

vi.mock('@tauri-apps/api/core', () => ({
  isTauri: () => true,
  invoke: vi.fn(),
  Channel: class {
    constructor(readonly onmessage: (value: unknown) => void) {}
  },
}))

const pond = {
  id: '51',
  membershipId: 'first-pond-join',
  login: 'river_pond',
  displayName: 'River_Pond',
  avatarUrl: '',
}
const other = {
  ...pond,
  id: '72',
  membershipId: 'other-join',
  login: 'other',
  displayName: 'Other',
}

test('signing out keeps the active exact-login conversation open with its draft', async () => {
  let account!: Channel<AccountStatus>
  let chat!: Channel<{
    channel: string
    update: { kind: 'joined' } | { kind: 'channel-resolved'; channel: typeof pond }
  }>
  const viewer = { id: 'viewer-id', login: 'riverfern' }
  let saved: (typeof pond)[] = []

  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === 'list_joined_channels') return saved

    if (
      name === 'observe_account' &&
      args &&
      'onChange' in args &&
      args.onChange instanceof Channel
    ) {
      account = args.onChange
      account.onmessage({ kind: 'signed-in', viewer })
    }

    if (name === 'open_channel' && args && 'onUpdate' in args && args.onUpdate instanceof Channel) {
      chat = args.onUpdate
    }
  })

  const app = mount(App)

  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('input[aria-label="Search Twitch channels"]').setValue(' River_Pond ')
    await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
    await flushPromises()

    expect(invoke).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({
        login: 'river_pond',
        viewerId: 'viewer-id',
      }),
    )
    saved = [pond]
    chat.onmessage({ channel: pond.login, update: { kind: 'channel-resolved', channel: pond } })
    chat.onmessage({ channel: pond.login, update: { kind: 'joined' } })
    await flushPromises()
    await app.get('button[aria-label="Open Home"]').trigger('click')
    await app.get('nav button[aria-label="Open river_pond chat"]').trigger('click')

    expect(app.get('main').attributes('aria-label')).toBe('#river_pond')
    expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === 'open_channel')).toHaveLength(2)
    await draftField(app).fill('draft before sign-out')
    account.onmessage({ kind: 'signed-out' })
    await flushPromises()

    expect(app.get('main').attributes('aria-label')).toBe('#river_pond')
    expect(draftField(app).text).toBe('draft before sign-out')
    expect(invoke).toHaveBeenCalledWith(
      'open_guest_channel',
      expect.objectContaining({ broadcasterId: pond.id, membershipId: pond.membershipId }),
    )
    expect(app.get('button[aria-label="Send message"]').attributes('disabled')).toBeDefined()
    expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === 'open_channel')).toHaveLength(2)
    expect(invoke).toHaveBeenCalledWith(
      'close_channel',
      expect.objectContaining({ selection: expect.any(String) }),
    )
  } finally {
    app.unmount()
  }
})

test('the native receipt and EventSub echo produce one row through the Windows workspace', async () => {
  let feed!: Channel<{ channel: string; update: ChatUpdate }>
  const viewer = { id: '42', login: 'riverfern' }

  vi.mocked(invoke)
    .mockClear()
    .mockImplementation(async (name, args) => {
      if (name === 'list_joined_channels') return []

      if (
        name === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      ) {
        args.onChange.onmessage({ kind: 'signed-in', viewer })
      }

      if (
        name === 'open_channel' &&
        args &&
        'onUpdate' in args &&
        args.onUpdate instanceof Channel
      ) {
        feed = args.onUpdate
        args.onUpdate.onmessage(recorded.joined)
      }

      if (name === 'send_chat_message') {
        feed.onmessage({
          channel: recorded.echo.channel,
          update: { ...recorded.echo.update, kind: 'message' },
        })
        return recorded.accepted
      }
    })
  const app = mount(App)

  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('input[aria-label="Search Twitch channels"]').setValue('pond')
    await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
    await draftField(app).fill('Evening, pond.')
    await app.get('button[aria-label="Send message"]').trigger('click')
    await flushPromises()

    expect(app.findAll('[data-message-id="pond-1"]')).toHaveLength(1)
    expect(app.get('[data-message-id="pond-1"]').text()).toContain('RiverFern')
    expect(draftField(app).text).toBe('')
    expect(
      vi.mocked(invoke).mock.calls.filter(([name]) => name === 'send_chat_message'),
    ).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test('Home restores saved channels by ID and Leave removes an unavailable chat across launches', async () => {
  let saved = [pond, other]
  let signedIn = true
  let app = mountWithWorkspace()

  function mountWithWorkspace() {
    vi.mocked(invoke).mockImplementation(async (name, args) => {
      if (name === 'list_joined_channels') return [...saved]

      if (
        name === 'observe_account' &&
        args &&
        'onChange' in args &&
        args.onChange instanceof Channel
      ) {
        args.onChange.onmessage(
          signedIn
            ? { kind: 'signed-in', viewer: { id: '42', login: 'viewer' } }
            : { kind: 'signed-out' },
        )
      }

      if (
        name === 'open_channel' &&
        args &&
        'onUpdate' in args &&
        args.onUpdate instanceof Channel
      ) {
        const channel = saved.find((entry) => entry.id === args.broadcasterId)

        if (!channel || args.membershipId !== channel.membershipId) {
          throw new Error('Restore must use the saved broadcaster ID and membership.')
        }

        args.onUpdate.onmessage({ channel: channel.login, update: { kind: 'not-found' } })
      }

      if (name === 'leave_channel' && args && 'id' in args) {
        expect(args).toMatchObject({ id: pond.id, membershipId: pond.membershipId })
        saved = saved.filter((channel) => channel.id !== args.id)
        return true
      }
    })

    return mount(App, { attachTo: document.body })
  }

  try {
    await flushPromises()
    expect(app.get('main h1').text()).toBe('hi')
    expect(
      app.findAll('nav [aria-label$=" chat"]').map((button) => button.attributes('aria-label')),
    ).toEqual(['Open river_pond chat', 'Open other chat'])

    await app.get('nav button[aria-label="Open river_pond chat"]').trigger('click')
    await flushPromises()
    expect(app.text()).toContain('Channel not found')
    await draftField(app).fill('discard me')
    await app.get('nav button[aria-label="Open Home"]').trigger('click')
    await app.get('nav button[aria-label="Open river_pond chat"]').trigger('click')
    expect(draftField(app).text).toBe('discard me')

    app.unmount()
    signedIn = false
    app = mountWithWorkspace()
    await flushPromises()
    await app.get('nav button[aria-label="Open river_pond chat"]').trigger('click')
    expect(draftField(app).text).toBe('')

    const leaving = app.get<HTMLButtonElement>('nav button[aria-label="Open river_pond chat"]')
    leaving.element.focus()
    await leaving.trigger('keydown', { key: 'F10', shiftKey: true })
    await app.get('[role="menu"]').trigger('keydown', { key: 'ArrowDown' })
    await app.get('[role="menu"]').trigger('keydown', { key: 'ArrowDown' })
    expect(document.activeElement?.textContent).toBe('Leave chat')
    await app.get('[role="menu"] .leave-channel').trigger('click')
    await flushPromises()
    expect(document.activeElement).toBe(app.get('button[aria-label="Search chats"]').element)

    app.unmount()
    app = mountWithWorkspace()
    await flushPromises()
    expect(app.get('main h1').text()).toBe('hi')
    expect(app.find('nav button[aria-label="Open river_pond chat"]').exists()).toBe(false)
    expect(app.find('nav button[aria-label="Open other chat"]').exists()).toBe(true)
  } finally {
    app.unmount()
  }
})

test.each([
  { input: 'keyboard', focus: 'draft' },
  { input: 'mouse', focus: 'draft' },
  { input: 'mouse', focus: 'Home' },
])('leaving a background chat by $input returns focus to $focus', async ({ input, focus }) => {
  let saved = [pond, other]
  let finishLeave!: () => void
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === 'list_joined_channels') return [...saved]
    if (command !== 'leave_channel') return

    await new Promise<void>((resolve) => {
      finishLeave = resolve
    })
    saved = [pond]
  })

  const app = mount(App, { attachTo: document.body })

  try {
    await flushPromises()
    await app.get('nav [aria-label="Open river_pond chat"]').trigger('click')
    const draft = draftField(app)
    const otherEntry = app.get<HTMLButtonElement>('nav [aria-label="Open other chat"]')

    await draft.fill('Still here')
    draft.element.focus()
    const previous =
      focus === 'Home'
        ? app.get<HTMLButtonElement>('[aria-label="Open Home"]').element
        : draft.element
    previous.focus()

    if (input === 'keyboard') {
      app.get<HTMLButtonElement>('nav [aria-label="Open Home"]').element.focus()
      otherEntry.element.focus()
      await otherEntry.trigger('keydown', { key: 'F10', shiftKey: true })
      await app.get('[role="menu"]').trigger('keydown', { key: 'ArrowDown' })
      await app.get('[role="menu"]').trigger('keydown', { key: 'ArrowDown' })
      expect(document.activeElement?.textContent).toBe('Leave chat')
    } else {
      await otherEntry.trigger('pointerdown', { button: 2 })
      otherEntry.element.focus()
      await otherEntry.trigger('contextmenu', { button: 2 })
    }

    await app.get('[role="menu"] .leave-channel').trigger('click')
    expect(document.activeElement).toBe(previous)
    finishLeave()
    await flushPromises()

    expect(document.activeElement).toBe(previous)
    expect(draft.text).toBe('Still here')
    expect(app.get('main').attributes('aria-label')).toBe('#river_pond')
    expect(app.find('nav [aria-label="Open other chat"]').exists()).toBe(false)
  } finally {
    app.unmount()
  }
})

test('a delayed Leave closes the old chat and keeps the membership created in another window', async () => {
  let saved = [pond]
  let finishLeave!: () => void

  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === 'list_joined_channels') return [...saved]

    if (name === 'leave_channel') {
      await new Promise<void>((resolve) => {
        finishLeave = resolve
      })
      saved = [{ ...pond, membershipId: 'rejoined-pond', displayName: 'River Pond Again' }]

      return false
    }
  })

  const app = mount(App, { attachTo: document.body })

  try {
    await flushPromises()
    const entry = app.get('nav button[aria-label="Open river_pond chat"]')
    await entry.trigger('contextmenu')
    await app.get('[role="menu"] .leave-channel').trigger('click')
    await entry.trigger('click')
    finishLeave()
    await flushPromises()

    expect(
      app.get('nav button[aria-label="Open river_pond chat"]').attributes('data-tooltip'),
    ).toBe('River Pond Again')
    expect(document.activeElement).toBe(app.get('button[aria-label="Search chats"]').element)
  } finally {
    app.unmount()
  }
})
