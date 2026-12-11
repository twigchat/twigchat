import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import viewerEmotes from '../../tests/fixtures/viewer-emotes.json'
import archivedMessage from '../../tests/fixtures/archived-message.json'
import { defaultMessageQueueDelayMs } from '../../src/features/settings/chatTiming.ts'

function profile(id, login) {
  return { id, login, displayName: `${login} on the river`, avatarUrl: '' }
}

const pond = profile('51', 'pond')
const fern = profile('72', 'fern')
const reed = profile('80', 'reed')
const directory = [pond, fern, reed, profile('93', 'drift')]
const kickChannel = { ...profile('107', 'sunset'), platform: 'kick' }
const streams = [
  {
    id: pond.id,
    streamId: 'pond-morning',
    startedAt: new Date(Date.now() - 75 * 60_000).toISOString(),
    title: 'Fishing by the old bridge at sunset',
    thumbnail: 'https://static-cdn.jtvnw.net/previews-ttv/live_user_pond-{width}x{height}.jpg',
    gameName: 'Stardew Valley',
    viewerCount: window.replayAudience ?? 0,
  },
  { id: reed.id, title: 'Planting season', gameName: 'Fields of Mistria', viewerCount: 12345 },
]
const offline = { isLive: false, title: 'Forest walk', gameName: 'Just Chatting' }
const pondEmotes = {
  ...Object.fromEntries(
    Array.from({ length: 18 }, (_, i) => [
      `River${i}`,
      { id: `river-${i}`, src: '/replay/Koi.svg', width: 32, height: 32 },
    ]),
  ),
  ...Object.fromEntries(
    ['Kappa', 'Keepo', 'Koi'].map((name) => [
      name,
      { id: name, src: `/replay/${name}.svg`, width: 32, height: 32 },
    ]),
  ),
  '4House': { id: 'pond-house', src: '/replay/pond-house.svg', width: 32, height: 32 },
  Wide: {
    id: 'wide',
    src: 'https://cdn.7tv.app/emote/wide/1x.webp',
    srcset: [1, 2, 3, 4]
      .map((scale) => `https://cdn.7tv.app/emote/wide/${scale}x.webp ${70 * scale}w`)
      .join(', '),
    previewSrc: 'https://cdn.7tv.app/emote/wide/4x.webp',
    width: 70,
    height: 28,
  },
  Wave: { id: 'wave', src: '/replay/wave.gif', width: 70, height: 28 },
  Hat: { id: 'hat', src: '/replay/hat.svg', width: 32, height: 32, zeroWidth: true },
  Flower: { id: 'flower', src: '/replay/flower.svg', width: 20, height: 28, zeroWidth: true },
  Missing: { id: 'missing', src: '/replay/missing.webp', width: 28, height: 28, zeroWidth: true },
}
const joined = new Map()
const fernEmotes = {
  '4House': { ...pondEmotes['4House'], id: 'fern-house', src: '/replay/fern-house.svg' },
  Wave: { ...pondEmotes.Wave, id: 'fern-wave', src: '/replay/fern-wave.gif' },
  Hat: pondEmotes.Hat,
}
const catalogueReads = []
const feeds = new Map()
const savedViewers = new Map()
let kickAccounts = {
  configured: !!window.kickPublisherReplay,
  publicClient: !!window.kickPublisherReplay,
  directChat: !!window.kickPublisherReplay || !!window.kickChatReplay,
  clientId: window.kickPublisherReplay ? 'replay-desktop-client' : null,
  selected: null,
  saved: [],
}
let accountUpdates
let generation = 0

function join(profile) {
  const channel = {
    ...profile,
    membershipId: crypto.randomUUID(),
    streamLinks: [
      {
        url:
          (profile.platform === 'kick' ? 'https://kick.com/' : 'https://www.twitch.tv/') +
          profile.login,
      },
    ],
  }
  joined.set(profile.id, channel)

  return channel
}

join(pond).keepConnection = window.replayKeepConnection !== false
join(fern).keepConnection = window.replayKeepConnection !== false
for (const [id, login, platform] of window.extraJoinedChannels ?? []) {
  join({ ...profile(id, login), platform })
}

function publish(login, update) {
  const feed = feeds.get(login)

  if (!feed) throw new Error(`No open reader for ${login}`)

  feed.onUpdate.onmessage({ channel: login, update })
}

window.chatReplay = {
  linkPane: null,
  streamWindowChanges: [],
  chatFocusChanges: [],
  mentionSounds: 0,
  liveNotifications: [],
  streams,
  viewerEmoteReads: [],
  sends: [],
  whisperSends: [],
  colorRequests: [],
  openedLinks: [],
  catalogueReads,
  publish,
  messages(login, start, count) {
    for (let i = start; i < start + count; i++) {
      publish(login, {
        kind: 'message',
        id: `${login}-${i}`,
        senderId: 'river',
        senderName: 'River',
        timestamp: new Date(Date.UTC(2026, 0, 1, 12, 0, i)).toISOString(),
        text: `Message ${i}. ${'Over the bridge and through the reeds. '.repeat(i % 4)}`,
      })
    }
  },
  deleteMessage(login, id) {
    publish(login, { kind: 'delete', id, eventId: `deleted-${id}` })
  },
  signOut() {
    const update = { kind: 'signed-out', generation: ++generation }
    accountUpdates.onmessage(update)

    return update
  },
  signIn(viewer = { id: '1', login: 'viewer' }, nextGeneration = ++generation) {
    savedViewers.set(viewer.id, viewer)
    const update = {
      kind: 'signed-in',
      viewer,
      generation: nextGeneration,
    }
    accountUpdates.onmessage(update)

    return update
  },
}

window.isTauri = true
mockWindows('main')
mockIPC(async (command, args) => {
  if (window.presenceReplay && command.includes('seven_tv'))
    window.presenceReplay.calls.push(command)
  switch (command) {
    case 'observe_account':
      accountUpdates = args.onChange
      return window.chatReplay.signIn()
    case 'kick_account_status':
      return kickAccounts
    case 'kick_sign_in': {
      const viewer = { id: '42', login: 'kick-viewer' }
      kickAccounts = { ...kickAccounts, saved: [viewer], selected: viewer }
      return kickAccounts
    }
    case 'select_kick_account':
      kickAccounts = {
        ...kickAccounts,
        selected: kickAccounts.saved.find(({ id }) => id === args.viewerId) ?? null,
      }
      return kickAccounts
    case 'list_joined_channels':
      return [...joined.values()]
    case 'observe_whispers':
      window.chatReplay.inbox = args.onMessage
      return
    case 'resolve_whisper_recipient':
      return directory.find((peer) => peer.login === args.login)
    case 'send_whisper':
      window.chatReplay.whisperSends.push(args)
      return window.pendingWhisper
    case 'viewer_chat_color':
      window.chatReplay.colorRequests.push(args)
      return window.pendingColor ?? args.color ?? '#00FF00'
    case 'get_user_scripts':
      return JSON.parse(localStorage.getItem('userScripts') ?? '[]')
    case 'edit_user_scripts': {
      const scripts = JSON.parse(localStorage.getItem('userScripts') ?? '[]')
      const edit = args.edit
      if (edit.kind === 'add')
        scripts.push({ name: edit.name, source: edit.source, enabled: true, topLevelOnly: false })
      if (edit.kind === 'enable')
        scripts.find((script) => script.name === edit.name).enabled = edit.enabled
      const saved =
        edit.kind === 'remove' ? scripts.filter((script) => script.name !== edit.name) : scripts
      localStorage.setItem('userScripts', JSON.stringify(saved))
      return saved
    }
    case 'get_chat_appearance':
      return {
        layout: 'stacked',
        showAvatars: true,
        moderatorBadgesOnly: false,
        repeatIntervalMs: 1500,
        messageQueueDelayMs: defaultMessageQueueDelayMs,
        fontSizePercent: 100,
        emoteSizePercent: 100,
        loadRecentChatHistory: false,
        ...JSON.parse(localStorage.getItem('chatAppearance')),
      }
    case 'decode_recent_messages':
      return window.recentChatReplay?.(args.lines) ?? []
    case 'save_chat_appearance':
      localStorage.setItem('chatAppearance', JSON.stringify(args.appearance))
      return
    case 'get_chat_filters':
      return (
        JSON.parse(localStorage.getItem('chatFilters')) ?? {
          terms: [],
          users: [],
          weebFilter: false,
        }
      )
    case 'save_chat_filters':
      localStorage.setItem('chatFilters', JSON.stringify(args.filters))
      return
    case 'get_notepad':
      return JSON.parse(localStorage.getItem('notepad') ?? '{}')
    case 'edit_notepad': {
      const notes = JSON.parse(localStorage.getItem('notepad') ?? '{}')
      if (args.text == null) delete notes[args.command]
      else notes[args.command] = args.text
      localStorage.setItem('notepad', JSON.stringify(notes))
      return notes
    }
    case 'get_emote_usage':
      return window.rankingReplay?.read() ?? {}
    case 'set_chat_focused':
      window.chatReplay.chatFocusChanges.push(args.channel?.login ?? null)
      return
    case 'get_chat_statistics':
      return (
        window.statisticsReplay ?? {
          focusedTime: { byChannel: {}, earlierMs: 0 },
          days: [{ date: '2026-11-29', count: 0 }],
          messagesByDay: {},
          favoriteEmotes: [],
        }
      )
    case 'record_emote_usage':
      return window.rankingReplay?.record(args.emoteNames) ?? {}
    case 'get_better_ttv_emotes':
      return window.betterTtvReplay?.[args.broadcasterId ?? 'global'] ?? {}
    case 'get_franker_face_z_emotes':
      return window.frankerFaceZReplay?.[args.broadcasterId ?? 'global'] ?? {}
    case 'get_seven_tv_emotes':
      catalogueReads.push(args.broadcasterId ?? 'global')
      if (args.broadcasterId === pond.id && window.firstPondLookup) await window.firstPondLookup
      return {
        kind: 'ready',
        setId: args.broadcasterId ?? 'global',
        emotes:
          window.rankingReplay?.rooms[args.broadcasterId] ??
          (args.broadcasterId === pond.id
            ? pondEmotes
            : args.broadcasterId === fern.id
              ? fernEmotes
              : { '4House': { ...pondEmotes['4House'], src: '/replay/global-house.svg' } }),
      }
    case 'get_viewer_emotes':
      window.chatReplay.viewerEmoteReads.push(args)
      return window.viewerEmoteLookup(args, viewerEmotes)
    case 'get_personal_seven_tv_emotes':
      return window.personalSevenTvLookup?.(args.viewerId) ?? {}
    case 'watch_seven_tv_channels':
      window.presenceReplay?.watch(args)
      return
    case 'get_chat_badges':
      return window.badgeReplay?.read(args.broadcasterId) ?? {}
    case 'get_profile_avatars':
      return window.avatarReplay?.read(args.userIds) ?? { avatars: {} }
    case 'get_chatter_profile':
      if (args.userId === fern.id) return { ...fern, displayName: 'Fern' }
      if (args.login)
        return {
          id: '20',
          login: args.login,
          displayName: args.login,
          description: 'Profile by login',
        }
      return {
        login: 'river',
        displayName: 'River',
        createdAt: '2017-09-20T00:00:00Z',
        description: 'About the river',
      }
    case 'decode_archived_messages':
      return args.channel === 'pond' && args.lines.includes(archivedMessage.raw)
        ? [archivedMessage.decoded]
        : []
    case 'twitch_device_sign_in':
      if (window.holdPhoneConsent) {
        args.onDeviceReady.onmessage({
          verificationUri: 'https://www.twitch.tv/activate?public=true&device-code=ABCDEFGH',
          userCode: 'ABCDEFGH',
        })
        await new Promise((resolve) => {
          window.finishPhoneConsent = resolve
        })
      }
      return window.chatReplay.signIn({ id: '1', login: 'viewer', canReadEmotes: true })
    case 'copy_sign_in_link':
      args.onLinkCopied.onmessage(null)
      if (window.holdClipboardConsent) {
        await new Promise((resolve) => {
          window.finishClipboardConsent = resolve
        })
      }
      return window.chatReplay.signIn(window.nextConsentViewer)
    case 'list_saved_accounts':
      return [...savedViewers.values()]
    case 'select_saved_account':
      return args.viewerId
        ? window.chatReplay.signIn(savedViewers.get(args.viewerId))
        : window.chatReplay.signOut()
    case 'remove_inactive_account':
      savedViewers.delete(args.viewerId)
      return
    case 'remove_account':
      savedViewers.delete(args.viewerId)
      return window.chatReplay.signOut()
    case 'search_twitch_channels':
      return directory
        .filter((channel) => channel.displayName.includes(args.query.toLowerCase()))
        .map((channel) => (channel.id === fern.id ? { ...channel, ...offline } : channel))
    case 'get_channel_streams':
      return {
        kind: 'ready',
        streams: window.chatReplay.streams.filter(({ id }) => args.broadcasterIds.includes(id)),
      }
    case 'search_kick_channels':
      return args.query === kickChannel.login
        ? [{ ...kickChannel, ...window.kickStreamReplay }]
        : []
    case 'get_kick_channel_streams':
      return window.kickStreamReplay ? [{ ...kickChannel, ...window.kickStreamReplay }] : []
    case 'get_kick_default_emotes':
      throw new Error('Kick returned HTTP 403 for the public catalogue.')
    case 'get_kick_profile_avatars':
      return Object.fromEntries(
        args.userIds.flatMap((id) =>
          window.kickProfileReplay?.[id]?.src ? [[id, window.kickProfileReplay[id].src]] : [],
        ),
      )
    case 'open_kick_channel': {
      const channel = joined.get(args.broadcasterId) ?? join(kickChannel)
      feeds.set(channel.login, args)
      publish(channel.login, { kind: 'channel-resolved', channel })
      publish(channel.login, { kind: 'joined' })
      if (!window.waitForKickHistory) publish(channel.login, { kind: 'history-ready' })
      return
    }
    case 'open_guest_channel':
    case 'open_channel': {
      const match = directory.find((entry) =>
        args.broadcasterId ? entry.id === args.broadcasterId : entry.login === args.login,
      )
      const channel = joined.get(match.id) ?? join(match)
      feeds.set(args.login, args)
      publish(args.login, { kind: 'channel-resolved', channel })
      publish(args.login, { kind: 'joined' })

      return
    }
    case 'retry_chat_sending':
      for (const [login, feed] of feeds) {
        if (feed.selection === args.selection) publish(login, { kind: 'sending-ready' })
      }
      return
    case 'send_chat_message': {
      const [login, feed] = [...feeds].find(([, feed]) => feed.selection === args.selection)
      const viewer = savedViewers.get(feed.viewerId)
      const send = { login, text: args.text }
      if (args.replyParentMessageId) send.replyParentMessageId = args.replyParentMessageId
      window.chatReplay.sends.push(send)
      if (window.sendReplay) return window.sendReplay(args)
      if (window.rankingReplay) return window.rankingReplay.send(args)

      return {
        kind: 'accepted',
        id: 'sent-' + window.chatReplay.sends.length,
        senderId: viewer.id,
        senderName: viewer.login,
        text: args.text,
      }
    }
    case 'send_kick_chat_message': {
      const viewer = kickAccounts.selected
      if (!viewer || viewer.id !== args.viewerId) throw new Error('Sign in to send')
      if (window.sendReplay) return window.sendReplay(args)
      return {
        kind: 'accepted',
        id: 'kick-sent',
        senderId: viewer.id,
        senderName: viewer.login,
        text: args.text,
      }
    }
    case 'close_kick_channel':
    case 'close_channel':
      for (const [login, feed] of feeds) {
        if (feed.selection === args.selection) feeds.delete(login)
      }
      return
    case 'play_mention_sound':
      window.chatReplay.mentionSounds++
      return
    case 'notify_go_live':
      window.chatReplay.liveNotifications.push(args)
      return
    case 'set_sidebar_tooltip':
      window.chatReplay.sidebarTooltip = args.tip
      return
    case 'set_channel_menu':
      if (!window.replayChannelMenu) return false
      window.chatReplay.menuSession = args.open ? args.session : null
      return true
    case 'present_channel_menu':
      window.chatReplay.menuRects = args.rects
      return
    case 'set_stream_link_pane':
      window.chatReplay.linkPane = args.page
      return
    case 'fit_stream_window':
      window.chatReplay.streamWindowChanges.push(args.open)
      return
    case 'edit_stream_link': {
      const channel = [...joined.values()].find((entry) => entry.membershipId === args.membershipId)
      const links = (channel.streamLinks ?? []).filter((link) => link.url !== args.url)

      if (!args.remove) links.push({ url: args.url })
      joined.set(channel.id, { ...channel, streamLinks: links })
      return
    }
    case 'open_chat_link':
      window.chatReplay.openedLinks.push(args.url)
      return
    case 'move_joined_channel': {
      const entries = [...joined.values()]
      const source = entries.find((entry) => entry.membershipId === args.membershipId)
      const ordered = entries.filter((entry) => entry !== source)
      const target = ordered.findIndex((entry) => entry.membershipId === args.target)
      if (!source || target === -1) return

      ordered.splice(target + Number(args.after), 0, source)
      joined.clear()
      for (const entry of ordered) joined.set(entry.id, entry)
      return
    }
    case 'set_channel_preference': {
      const channel = [...joined.values()].find((entry) => entry.membershipId === args.membershipId)

      if (channel) joined.set(channel.id, { ...channel, [args.preference]: args.enabled })
      return
    }
    case 'leave_channel':
      if (joined.get(args.id)?.membershipId !== args.membershipId) return false

      return joined.delete(args.id)
    default:
      throw new Error(`Unexpected desktop command: ${command}`)
  }
})

await import('../../src/main.ts')
