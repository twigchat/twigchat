import { invokeCommand, message } from './joinedChats.fixture'
import { Channel } from '@tauri-apps/api/core'
import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import App from '../../App.vue'
import type { KickAccount } from '../account/useKickAccount'
import type { AccountUpdate } from '../account/useTwitchAccount'
import type { ChatUpdate } from '../chat/conversation'
import { draftField } from '../chat/draftField.fixture'
import { settleChat } from '../chat/settleChat.fixture'
import { defaultSettings } from '../settings/chatSettings'
import type { ChannelProfile, JoinedChannel } from './useJoinedChannels'

const twitch: JoinedChannel = {
  id: '51',
  login: 'pond',
  displayName: 'Twitch Pond',
  avatarUrl: '',
  membershipId: 'twitch-room',
}
const kickProfile: ChannelProfile = {
  platform: 'kick',
  id: '51',
  login: 'pond',
  displayName: 'Kick Pond',
  avatarUrl: '',
}
const kick: JoinedChannel = { ...kickProfile, membershipId: 'kick-room' }
const kickViewer = { id: '7', login: 'kick-reader' }
const twitchViewer = { id: '9', login: 'twitch_reader' }
const kickEntry = 'nav [aria-label="Open pond Kick chat"]'
const twitchEntry = 'nav [aria-label="Open pond chat"]'
const kickArtwork = 'https://files.kick.com/emotes/42/fullsize'

const localRegistration = {
  configured: true,
  publicClient: false,
  directChat: false,
  clientId: 'local-app',
  selected: kickViewer,
  saved: [kickViewer],
}
const guest = {
  configured: true,
  publicClient: true,
  directChat: true,
  clientId: 'desktop-app',
  selected: null,
  saved: [],
}

function openWorkspace(
  joinedKick = false,
  registration: NonNullable<KickAccount['status']['value']> = localRegistration,
  kickStreams: () => unknown = () => [{ ...kickProfile, isLive: true, viewerCount: 123 }],
) {
  let saved = joinedKick ? [twitch, kick] : [twitch]
  let accounts!: Channel<AccountUpdate>
  type Update =
    | ChatUpdate
    | { kind: 'kick-reception'; reason: string | null }
    | { kind: 'history-ready' }
  const feeds = new Map<string, { selection: string; publish(update: Update): void }>()
  invokeCommand.mockReset().mockImplementation(async (command, args) => {
    switch (command) {
      case 'kick_account_status':
        return registration
      case 'kick_sign_in':
        registration = { ...registration, selected: kickViewer, saved: [kickViewer] }
        return registration
      case 'observe_account':
        if (args && 'onChange' in args && args.onChange instanceof Channel) {
          accounts = args.onChange
          accounts.onmessage({ kind: 'signed-in', viewer: twitchViewer, generation: 1 })
        }
        return
      case 'get_chat_filters':
        return { terms: ['muted'], users: [], weebFilter: false }
      case 'get_chat_appearance':
        return defaultSettings
      case 'list_joined_channels':
        return [...saved]
      case 'search_kick_channels':
        return [kickProfile]
      case 'get_channel_streams':
        return { kind: 'ready', streams: [] }
      case 'get_kick_channel_streams':
        return kickStreams()
      case 'get_seven_tv_emotes':
        if (args && 'platform' in args && args.platform === 'kick')
          return {
            kind: 'ready',
            setId: 'kick-seven-tv',
            emotes: { SharedWave: { id: 'fixture', src: '/replay/seven-tv-wave.svg' } },
          }
        return { kind: 'ready', setId: null, emotes: {} }
      case 'get_kick_default_emotes':
        return { PondWave: { id: '42', src: kickArtwork }, SharedWave: { id: '43', src: '/kick' } }
      case 'get_profile_avatars':
        return { avatars: {} }
      case 'get_emote_usage':
      case 'get_chat_badges':
      case 'get_notepad':
      case 'get_personal_seven_tv_emotes':
      case 'get_kick_personal_seven_tv_emotes':
      case 'get_better_ttv_emotes':
      case 'get_franker_face_z_emotes':
        return {}
      case 'open_channel':
      case 'open_kick_channel': {
        if (!args || !('onUpdate' in args) || !(args.onUpdate instanceof Channel))
          throw new Error('Missing native channel')
        const channel = command === 'open_kick_channel' ? kick : twitch
        if (!saved.some((row) => row.membershipId === channel.membershipId)) saved.push(channel)
        const events = args.onUpdate
        const publish = (update: Update | { kind: 'channel-resolved'; channel: JoinedChannel }) =>
          events.onmessage({ channel: channel.login, update })
        feeds.set(channel.membershipId, { selection: String(args.selection), publish })
        publish({ kind: 'channel-resolved', channel })
        publish({ kind: 'joined' })
        return
      }
      case 'set_channel_preference':
        if (args && 'membershipId' in args) {
          const { membershipId, preference, enabled } = args

          if (preference === 'keepConnection' || preference === 'categoryChangeNotifications')
            saved = saved.map((row) =>
              row.membershipId === membershipId ? { ...row, [preference]: enabled === true } : row,
            )
        }
        return
      case 'send_kick_chat_message':
        if (args && 'text' in args)
          return {
            kind: 'accepted',
            id: 'kick-reply',
            senderId: kickViewer.id,
            senderName: kickViewer.login,
            text: args.text,
          }
    }
  })
  return {
    app: mount(App),
    feeds,
    changeTwitch: (state: AccountUpdate) => accounts.onmessage(state),
    switchTwitch: () =>
      accounts.onmessage({
        kind: 'signed-in',
        generation: 2,
        viewer: { id: '10', login: 'other_twitch' },
      }),
  }
}

test.each([
  ['Kick', kickEntry, kick.membershipId, kickViewer, twitchViewer],
  ['Twitch', twitchEntry, twitch.membershipId, twitchViewer, kickViewer],
] as const)(
  '%s alerts for direct replies and whole names of its viewer',
  async (_, entry, membership, viewer, other) => {
    const { app, feeds } = openWorkspace(true)
    try {
      await flushPromises()
      await app.get(entry).trigger('click')
      await flushPromises()
      const { publish } = feeds.get(membership)!
      publish({ kind: 'history-ready' })

      const parent = {
        id: 'outside-history',
        senderId: viewer.id,
        senderName: 'EarlierName',
        text: 'Hello',
      }
      publish({ ...message('reply', 'muted but a direct reply'), replyParent: parent })
      publish(message('bare-name', `Hey, ${viewer.login.toUpperCase()}!`))
      publish(message('at-name', `muted text @${viewer.login}`))
      publish({
        ...message('other-parent', 'Thanks!'),
        replyParent: {
          ...parent,
          senderId: other.id,
          senderName: viewer.login,
          text: viewer.login,
        },
      })
      publish(message('other-platform', `Hey @${other.login}!`))
      publish(message('longer-name', `Hey @${viewer.login}_fan!`))
      publish({ ...message('own-reply', 'Thanks!', viewer.id), replyParent: parent })
      await settleChat()

      expect({
        highlighted: app.findAll('.viewer-mention').map((row) => row.attributes('data-message-id')),
        sounds: invokeCommand.mock.calls.filter(([name]) => name === 'play_mention_sound').length,
      }).toEqual({ highlighted: ['reply', 'bare-name', 'at-name'], sounds: 3 })
    } finally {
      app.unmount()
    }
  },
)

test('a Kick reply still alerts when the feed only names the parent author', async () => {
  const { app, feeds } = openWorkspace(true)
  try {
    await flushPromises()
    await app.get(kickEntry).trigger('click')
    await flushPromises()
    const { publish } = feeds.get(kick.membershipId)!
    publish({ kind: 'history-ready' })
    publish({
      ...message('reply-with-name', 'Thanks!'),
      replyParent: { id: 'outside-history', senderName: 'Kick-Reader', text: 'Hello' },
    })
    await settleChat()

    expect(app.get('[data-message-id="reply-with-name"]').classes()).toContain('viewer-mention')
    expect(invokeCommand).toHaveBeenCalledWith('play_mention_sound')
  } finally {
    app.unmount()
  }
})

test('a fresh Ctrl+Enter tap retries a rejected Kick send with the draft intact', async () => {
  const { app } = openWorkspace(true)
  const original = invokeCommand.getMockImplementation()!
  let attempts = 0
  invokeCommand.mockImplementation((command, args) => {
    if (command === 'send_kick_chat_message' && ++attempts === 1)
      return Promise.reject('Kick declined the message.')

    return original(command, args)
  })

  try {
    await flushPromises()
    await app.get(kickEntry).trigger('click')
    await flushPromises()
    const draft = draftField(app)
    const field = app.get('[aria-label="Message draft"]')
    await draft.fill('Still here')
    const tap = async () => {
      await field.trigger('keydown', { key: 'Enter', ctrlKey: true })
      window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', ctrlKey: true }))
      await flushPromises()
    }

    await tap()
    expect(app.get('.toast [role="status"]').text()).toBe('Kick declined the message.')
    expect(draft.text).toBe('Still here')

    await tap()
    expect(attempts).toBe(2)
    expect(app.find('.toast [role="status"]').exists()).toBe(false)
    expect(draft.text).toBe('Still here')
  } finally {
    app.unmount()
  }
})

test('7TV comes first in Kick chats and only Kick matches send as native emotes', async () => {
  const { app } = openWorkspace(true)
  try {
    await flushPromises()
    await app.get(kickEntry).trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith('get_kick_default_emotes', { login: 'pond' })

    await app.get('[aria-label="Open emotes"]').trigger('click')
    expect(
      app
        .findAll('section[aria-label="7TV"], section[aria-label="Kick"]')
        .map((group) => group.attributes('aria-label')),
    ).toEqual(['7TV', 'Kick'])
    expect(
      app.get('section[aria-label="7TV"] button[aria-label="SharedWave"] img').attributes('src'),
    ).toBe('/replay/seven-tv-wave.svg')
    expect(app.find('section[aria-label="Kick"] button[aria-label="SharedWave"]').exists()).toBe(
      false,
    )
    const tile = app.get('section[aria-label="Kick"] button[aria-label="PondWave"]')
    expect(tile.get('img').attributes('src')).toBe(kickArtwork)
    await app.get('[aria-label="Close Emotes"]').trigger('click')

    await draftField(app).fill('Hi  PondWave 🐸 PondWave! PondWave SharedWave')
    await app.get('[aria-label="Send message"]').trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith(
      'send_kick_chat_message',
      expect.objectContaining({
        text: 'Hi  [emote:42:PondWave] 🐸 PondWave! [emote:42:PondWave] SharedWave',
        emoteNames: ['PondWave', 'PondWave', 'SharedWave'],
      }),
    )

    await app.get(twitchEntry).trigger('click')
    await flushPromises()
    await app.get('[aria-label="Open emotes"]').trigger('click')
    expect(app.find('section[aria-label="Kick"]').exists()).toBe(false)
  } finally {
    app.unmount()
  }
})

test('selecting a Kick chat reports its reader and switching to Twitch clears that selection', async () => {
  const { app, feeds } = openWorkspace(true, guest)
  try {
    await flushPromises()
    await app.get(kickEntry).trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith('set_kick_chat_selection', {
      selection: feeds.get(kick.membershipId)!.selection,
    })
    await app.get(twitchEntry).trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith('set_kick_chat_selection', { selection: null })
  } finally {
    app.unmount()
  }
})

test('a guest keeps a clean Kick composer and can sign in through Account to send the same draft', async () => {
  const { app, feeds } = openWorkspace(false, guest)
  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[placeholder="Search Kick chats"]').setValue('pond')
    const form = app.findAll('form')[1]
    expect(form.get('button').text()).toBe('Add')
    await form.trigger('submit')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith(
      'open_kick_channel',
      expect.objectContaining({ login: 'pond', viewerId: undefined }),
    )
    expect(invokeCommand).toHaveBeenCalledWith('get_kick_channel_streams', {
      broadcasterIds: ['51'],
    })
    const feed = feeds.get(kick.membershipId)!
    feed.publish(message('hello', 'Hello from Kick'))
    feed.publish({
      kind: 'kick-reception',
      reason: 'Kick returned an unsupported chat connection.',
    })
    await settleChat()
    expect(app.get('[data-message-id="hello"]').text()).toContain('Hello from Kick')
    await draftField(app).fill('Hello back')
    expect(app.get('[aria-label="Send message"]').attributes('disabled')).toBeDefined()
    expect(app.find('.compose-feedback').exists()).toBe(false)
    await app.get('[aria-label="Open Account"]').trigger('click')
    await app
      .findAll('button')
      .find((item) => item.text() === 'Kick accounts')!
      .trigger('click')
    const panel = app.get('.kick-account')
    expect(panel.find('details, input').exists()).toBe(false)
    expect(panel.text()).toContain('Copy sign-in link')
    await panel
      .findAll('button')
      .find((item) => item.text() === 'Copy sign-in link')!
      .trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith(
      'kick_sign_in',
      expect.objectContaining({ onLinkReady: expect.anything() }),
    )
    await app.get('[aria-label="Close Kick accounts"]').trigger('click')
    await flushPromises()
    feeds
      .get(kick.membershipId)!
      .publish({ kind: 'kick-reception', reason: 'Connecting to Kick chat…' })
    await flushPromises()
    expect(app.find('.compose-feedback').exists()).toBe(false)
    expect(app.get(kickEntry).attributes('aria-current')).toBe('page')
    expect(app.get('[data-message-id="hello"]').text()).toContain('Hello from Kick')
    expect(draftField(app).text).toBe('Hello back')
    await app.get('[aria-label="Send message"]').trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith(
      'send_kick_chat_message',
      expect.objectContaining({
        viewerId: kickViewer.id,
        text: 'Hello back',
      }),
    )
  } finally {
    app.unmount()
  }
})

test('a read-only build looks up and opens Kick chat without any app registration', async () => {
  const { app, feeds } = openWorkspace(false, {
    ...guest,
    configured: false,
    publicClient: false,
    clientId: null,
  })
  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[placeholder="Search Kick chats"]').setValue('pond')
    await vi.waitFor(() =>
      expect(app.find('[aria-label="Matching Kick channels"] button').exists()).toBe(true),
    )
    await app.get('[aria-label="Matching Kick channels"] button').trigger('click')
    await flushPromises()
    feeds.get(kick.membershipId)!.publish(message('guest', 'Welcome, reader'))
    await settleChat()
    expect(app.get('[data-message-id="guest"]').text()).toContain('Welcome, reader')
    expect(app.get('[aria-label="Message composer"]').text()).not.toContain('Sign in to send')
    expect(invokeCommand).toHaveBeenCalledWith('get_kick_channel_streams', {
      broadcasterIds: ['51'],
    })
    await app.get('[aria-label="Open Account"]').trigger('click')
    await app
      .findAll('button')
      .find((item) => item.text() === 'Kick accounts')!
      .trigger('click')
    expect(app.get('.kick-account').text()).toContain('Kick sign-in is unavailable.')
    expect(app.find('.kick-account details, .kick-account button').exists()).toBe(false)
  } finally {
    app.unmount()
  }
})

test('a public sign-in without a chat feed keeps saved rooms and offers Watch in Search chats', async () => {
  const { app } = openWorkspace(true, { ...guest, directChat: false })
  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[placeholder="Search Kick chats"]').setValue('pond')
    expect(app.findAll('form')[1].get('button').text()).toBe('Watch')
    expect(app.get('[role="status"]').text()).toContain('Live Kick chat is unavailable')
    await app.get(kickEntry).trigger('click')
    await flushPromises()
    expect(app.find('.compose-feedback').exists()).toBe(false)
    expect(invokeCommand).not.toHaveBeenCalledWith('open_kick_channel', expect.anything())
    expect(invokeCommand).not.toHaveBeenCalledWith('get_kick_channel_streams', expect.anything())
    await app.get('[aria-label="Open Account"]').trigger('click')
    await app
      .findAll('button')
      .find((item) => item.text() === 'Kick accounts')!
      .trigger('click')
    const panel = app.get('.kick-account')
    expect(panel.text()).toContain('Copy sign-in link')
    expect(panel.text()).not.toContain('Live Kick chat is unavailable')
    expect(panel.find('details, input').exists()).toBe(false)
    await panel
      .findAll('button')
      .find((item) => item.text() === 'Copy sign-in link')!
      .trigger('click')
    expect(invokeCommand).toHaveBeenCalledWith(
      'kick_sign_in',
      expect.objectContaining({ onLinkReady: expect.anything() }),
    )
  } finally {
    app.unmount()
  }
})

test.each([localRegistration, guest])(
  'Kick live status survives a Twitch retry and a delayed refresh (direct chat: $directChat)',
  async (registration) => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
    const live = { ...kickProfile, isLive: true, viewerCount: 123 }
    let finish!: (rows: (typeof live)[]) => void
    const streams = vi
      .fn()
      .mockReturnValueOnce([live])
      .mockImplementation(
        () =>
          new Promise((resolve) => {
            finish = resolve
          }),
      )
    const { app, changeTwitch } = openWorkspace(true, registration, streams)

    try {
      await flushPromises()
      const rail = app.get(kickEntry)
      const count = rail.get('.count').element
      expect(rail.text()).toContain('LIVE')

      changeTwitch({ kind: 'retrying', viewer: twitchViewer, generation: 1 })
      await flushPromises()
      expect(rail.text()).toContain('LIVE')
      expect(rail.get('.count').element).toBe(count)

      await vi.advanceTimersByTimeAsync(60_000)
      expect(rail.text()).toContain('LIVE')
      expect(rail.get('.count').element).toBe(count)
      finish([{ ...live, viewerCount: 124 }])
      await flushPromises()
      expect(rail.text()).toContain('124')
      expect(streams).toHaveBeenCalledTimes(2)
    } finally {
      app.unmount()
      vi.useRealTimers()
    }
  },
)

test('a guest sees Kick stream status and can opt into category change notifications', async () => {
  vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
  const offline = { ...kickProfile, isLive: false }
  const live = {
    ...kickProfile,
    isLive: true,
    viewerCount: 0,
    title: 'Morning',
    gameName: 'Art',
    startedAt: '2026-12-01T10:00:00Z',
    thumbnail: 'https://web.kick.com/api/v1/channels/19/thumbnail.jpeg',
  }
  const streams = vi
    .fn()
    .mockReturnValueOnce([offline])
    .mockReturnValueOnce([live])
    .mockReturnValueOnce([{ ...live, gameName: 'Chess' }])
    .mockReturnValue([offline])
  const { app } = openWorkspace(true, guest, streams)
  try {
    await flushPromises()
    const rail = app.get(kickEntry)
    expect(rail.attributes('aria-description')).toContain('Offline')
    expect(invokeCommand).not.toHaveBeenCalledWith('notify_go_live', expect.anything())
    const categorySetting = () =>
      app
        .findAll('[role="menuitemcheckbox"]')
        .find((item) => item.text() === 'Category change notifications')!

    await rail.trigger('contextmenu')
    expect(categorySetting().element.previousElementSibling?.textContent?.trim()).toBe(
      'Go-live notifications',
    )
    expect(categorySetting().attributes('aria-checked')).toBe('false')
    await categorySetting().trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith('set_channel_preference', {
      membershipId: kick.membershipId,
      preference: 'categoryChangeNotifications',
      enabled: true,
    })
    await rail.trigger('contextmenu')
    expect(categorySetting().attributes('aria-checked')).toBe('true')
    await app.get('[role="menu"]').trigger('keydown', { key: 'Escape' })

    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[placeholder="Search Kick chats"]').setValue('pond')
    await vi.advanceTimersByTimeAsync(250)
    const match = app.get('[aria-label="Matching Kick channels"] button')
    expect(match.text()).toContain('Offline')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(rail.attributes('aria-description')).toContain('Live, 0 viewers')
    for (const target of [rail, match]) {
      expect(target.attributes('data-tooltip-started-at')).toBe(live.startedAt)
      expect(target.attributes('data-tooltip-image')).toBe(live.thumbnail)
    }
    expect(match.text()).toContain('0 viewers')
    expect(invokeCommand).toHaveBeenCalledWith('notify_go_live', {
      platform: 'kick',
      channelLogin: 'pond',
      channelName: 'Kick Pond',
      streamTitle: 'Morning',
    })
    expect(invokeCommand).not.toHaveBeenCalledWith('notify_category_change', expect.anything())
    await vi.advanceTimersByTimeAsync(60_000)
    expect(invokeCommand.mock.calls.filter(([cmd]) => cmd === 'notify_category_change')).toEqual([
      ['notify_category_change', { channelName: 'Kick Pond', categoryName: 'Chess' }],
    ])
    await vi.advanceTimersByTimeAsync(60_000)
    expect(rail.attributes('aria-description')).toContain('Offline')
    expect(match.text()).toContain('Offline')
    expect(match.text()).not.toContain('viewers')
  } finally {
    app.unmount()
    vi.useRealTimers()
  }
})

test('a configured Kick search joins the right room and sends a reply as its Kick viewer', async () => {
  const { app, feeds, switchTwitch } = openWorkspace()
  try {
    await flushPromises()
    await app.get('button[aria-label="Search chats"]').trigger('click')
    const twitchSearch = app.get<HTMLInputElement>('[placeholder="Search Twitch chats"]')
    await twitchSearch.setValue('pond')
    expect(app.get('[aria-label="Matching Twitch channels"]').text()).toContain('Twitch Pond')
    await app.get('[placeholder="Search Kick chats"]').setValue('pond')
    expect(twitchSearch.element.value).toBe('')
    await vi.waitFor(() =>
      expect(app.find('[aria-label="Matching Kick channels"] button').exists()).toBe(true),
    )
    expect(app.find('[aria-label="Matching Twitch channels"]').exists()).toBe(false)
    await app.get('[aria-label="Matching Kick channels"] button').trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith('search_kick_channels', { query: 'pond' })
    expect(invokeCommand).toHaveBeenCalledWith(
      'open_kick_channel',
      expect.objectContaining({
        login: 'pond',
        broadcasterId: '51',
        viewerId: kickViewer.id,
      }),
    )
    expect(app.get(kickEntry).attributes('aria-current')).toBe('page')
    expect(app.get(twitchEntry).attributes('aria-current')).toBeUndefined()
    expect(invokeCommand).toHaveBeenCalledWith('get_kick_personal_seven_tv_emotes', {
      viewerId: kickViewer.id,
    })
    expect(invokeCommand).not.toHaveBeenCalledWith(
      'get_personal_seven_tv_emotes',
      expect.anything(),
    )
    const feed = feeds.get(kick.membershipId)!
    feed.publish({ ...message('earlier-mention', 'Earlier @kick-reader'), historical: true })
    feed.publish({ kind: 'history-ready' })
    await settleChat()
    expect(app.get('[data-message-id="earlier-mention"]').text()).toContain('@kick-reader')
    expect(invokeCommand).not.toHaveBeenCalledWith('play_mention_sound')
    feed.publish(message('hidden', 'muted for @twitch_reader'))
    feed.publish(message('mentioned', 'muted for @kick-reader'))
    feed.publish(message('original', 'Good morning'))
    await settleChat()
    expect(app.find('[data-message-id="hidden"]').exists()).toBe(false)
    expect(app.get('[data-message-id="mentioned"]').text()).toContain('@kick-reader')
    const row = app.get('[data-message-id="original"]')
    await row.get('[aria-label="Copy River\'s message to draft"]').trigger('click')
    expect(draftField(app).text).toBe('Good morning')
    await row.get('[aria-label="Reply to River\'s message"]').trigger('click')
    await draftField(app).fill('See you by the pond')
    switchTwitch()
    await flushPromises()
    expect(draftField(app).text).toBe('See you by the pond')
    await app.get('[aria-label="Send message"]').trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith(
      'send_kick_chat_message',
      expect.objectContaining({
        viewerId: kickViewer.id,
        selection: feed.selection,
        text: 'See you by the pond',
        replyParentMessageId: 'original',
      }),
    )
    expect(invokeCommand).not.toHaveBeenCalledWith('send_chat_message', expect.anything())
    expect(invokeCommand).not.toHaveBeenCalledWith('close_kick_channel', expect.anything())
    expect(draftField(app).text).toBe('')
    await draftField(app).fill('Another reply')
    invokeCommand.mockRejectedValueOnce(
      'Kick accepts up to 500 characters and 2,048 UTF-8 bytes per message.',
    )
    await app.get('[aria-label="Send message"]').trigger('click')
    await flushPromises()
    expect(app.text()).toContain('Kick accepts up to 500 characters')
    expect(draftField(app).text).toBe('Another reply')
  } finally {
    app.unmount()
  }
})

test('Keep connection keeps only the chosen membership reading and preserves its draft on return', async () => {
  const { app, feeds } = openWorkspace(true)
  try {
    await flushPromises()
    await app.get(kickEntry).trigger('click')
    await flushPromises()
    const feed = feeds.get(kick.membershipId)!
    await draftField(app).fill('Kick draft')
    await app.get(kickEntry).trigger('contextmenu')
    const keep = app.get('[role="menuitemcheckbox"]')
    expect(keep.text()).toBe('Keep connection')
    await keep.trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith('set_channel_preference', {
      membershipId: kick.membershipId,
      preference: 'keepConnection',
      enabled: true,
    })
    await app.get(twitchEntry).trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith(
      'open_channel',
      expect.objectContaining({
        viewerId: twitchViewer.id,
        membershipId: twitch.membershipId,
      }),
    )
    expect(draftField(app).text).toBe('')
    feed.publish(message('background', 'Hello from Kick'))
    await settleChat()
    expect(app.find('[data-message-id="background"]').exists()).toBe(false)
    expect(app.get(kickEntry).attributes('aria-description')).toContain('Unread')
    expect(app.get(twitchEntry).attributes('aria-description') ?? '').not.toContain('Unread')
    await app.get(kickEntry).trigger('click')
    await settleChat()
    expect(app.get('[data-message-id="background"]').text()).toContain('Hello from Kick')
    expect(draftField(app).text).toBe('Kick draft')
    expect(feeds.get(kick.membershipId)?.selection).toBe(feed.selection)
    expect(invokeCommand).not.toHaveBeenCalledWith('close_kick_channel', expect.anything())
    expect(invokeCommand).toHaveBeenCalledWith('close_channel', {
      selection: feeds.get(twitch.membershipId)?.selection,
    })
  } finally {
    app.unmount()
  }
})
