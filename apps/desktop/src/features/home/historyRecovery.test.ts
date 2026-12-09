import { Channel, invoke } from '@tauri-apps/api/core'
import { flushPromises } from '@vue/test-utils'
import { effectScope } from 'vue'
import { expect, test, vi } from 'vitest'
import type { ChannelAccess } from '../account/useTwitchAccount'
import type { ChatUpdate } from '../chat/conversation'
import { recentTwitchMessages } from '../chat/recentTwitchMessages'
import { useChannelSelection } from './useChannelSelection'
import type { JoinedChannel } from './useJoinedChannels'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class {
    constructor(readonly onmessage: (event: unknown) => void) {}
  },
}))
vi.mock('../chat/recentTwitchMessages', () => ({ recentTwitchMessages: vi.fn() }))

function message(id: string): Extract<ChatUpdate, { kind: 'message' }> {
  return {
    kind: 'message',
    id,
    senderId: 'reader',
    senderName: 'Reed',
    text: id,
    timestamp: new Date().toISOString(),
    historical: true,
  }
}

function workspace(platform: 'twitch' | 'kick', kind: 'guest' | 'viewer', allowHistory = true) {
  let channel: JoinedChannel = {
    platform,
    id: '51',
    login: 'pond',
    displayName: 'Pond',
    avatarUrl: '',
    membershipId: 'pond-membership',
    keepConnection: false,
  }
  const access: ChannelAccess =
    kind === 'guest'
      ? { kind, platform, generation: 0 }
      : { kind, platform, viewerId: '9', viewerLogin: 'viewer', generation: 0 }
  let batch = 0
  let automaticKickHistory = true
  let publish: (update: unknown) => void = () => {}
  vi.mocked(recentTwitchMessages)
    .mockReset()
    .mockImplementation(async () => [{ update: message('backfill-' + ++batch), deleted: false }])
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command, args) => {
      if (
        ['open_channel', 'open_guest_channel', 'open_kick_channel'].includes(command) &&
        args &&
        'onUpdate' in args &&
        args.onUpdate instanceof Channel
      ) {
        const onUpdate = args.onUpdate
        publish = (update: unknown) => onUpdate.onmessage({ channel: channel.login, update })
        publish({ kind: 'channel-resolved', channel })
        publish({ kind: 'joined' })
        if (platform === 'kick' && automaticKickHistory) {
          publish(message('backfill-' + ++batch))
          publish({ kind: 'history-ready' })
        }
      }
      return {}
    })
  const scope = effectScope()
  const selection = scope.run(() =>
    useChannelSelection(
      () => {},
      async () => {},
      undefined,
      undefined,
      undefined,
      undefined,
      () => allowHistory,
    ),
  )!
  function sync(keepConnection: boolean) {
    channel = { ...channel, keepConnection }
    selection.syncJoinedChannels([channel], access, access)
  }
  sync(false)

  return {
    scope,
    selection,
    sync,
    open: () => selection.open(channel, access),
    publish: (update: unknown) => publish(update),
    deferKickHistory: () => {
      automaticKickHistory = false
    },
  }
}

test.each([
  ['twitch', 'guest'],
  ['twitch', 'viewer'],
  ['kick', 'guest'],
  ['kick', 'viewer'],
] as const)(
  '%s %s backfills a gap after leaving and changing Keep connection',
  async (platform, kind) => {
    vi.useFakeTimers()
    const room = workspace(platform, kind)
    try {
      room.open()
      await flushPromises()
      const conversation = room.selection.current.value!.conversation
      expect(conversation.messages.map((line) => line.id)).toEqual(['backfill-1'])
      conversation.editDraft('saved draft')
      conversation.readingPosition.anchor = { id: 'backfill-1', offset: 12 }
      conversation.revealInitialHistory()
      room.selection.blur()
      await vi.advanceTimersByTimeAsync(60 * 60_000)
      room.sync(true)
      room.open()
      await flushPromises()
      await vi.advanceTimersByTimeAsync(60_000)
      expect(room.selection.current.value!.conversation).toBe(conversation)
      expect(conversation.draft).toBe('saved draft')
      expect(conversation.readingPosition.anchor).toEqual({ id: 'backfill-1', offset: 12 })
      expect(conversation.messages.map((line) => line.id)).toEqual(['backfill-1', 'backfill-2'])
      expect(conversation.unread).toBe(false)
      expect(invoke).not.toHaveBeenCalledWith('play_mention_sound')
      room.sync(false)
      room.selection.blur()
      await vi.advanceTimersByTimeAsync(60 * 60_000)
      room.open()
      await flushPromises()
      await vi.advanceTimersByTimeAsync(1000)
      expect(conversation.messages.map((line) => line.id)).toEqual([
        'backfill-1',
        'backfill-2',
        'backfill-3',
      ])
      expect(conversation.draft).toBe('saved draft')
      expect(conversation.readingPosition.anchor).toEqual({ id: 'backfill-1', offset: 12 })
    } finally {
      room.scope.stop()
      vi.useRealTimers()
    }
  },
)

test('quick Twitch visits cancel queued backfill and share the cooldown across reopened readers', async () => {
  vi.useFakeTimers()
  const room = workspace('twitch', 'guest')
  try {
    room.open()
    await flushPromises()
    room.selection.current.value!.conversation.revealInitialHistory()
    for (let visit = 0; visit < 10; visit++) {
      room.selection.blur()
      room.open()
      await flushPromises()
      await vi.advanceTimersByTimeAsync(500)
    }
    expect(recentTwitchMessages).toHaveBeenCalledTimes(1)
    await vi.advanceTimersByTimeAsync(25_000)
    expect(recentTwitchMessages).toHaveBeenCalledTimes(2)
    expect(room.selection.current.value!.conversation.initialHistory).toBe('done')
    room.sync(true)
    room.selection.blur()
    await vi.advanceTimersByTimeAsync(60_000)
    room.open()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(recentTwitchMessages).toHaveBeenCalledTimes(2)
  } finally {
    room.scope.stop()
    vi.useRealTimers()
  }
})

test.each(['failed', 'closed'] as const)(
  'a %s first Twitch request can recover on a later join',
  async (failure) => {
    vi.useFakeTimers()
    const room = workspace('twitch', 'viewer')
    try {
      let finish!: (value: []) => void
      vi.mocked(recentTwitchMessages).mockImplementationOnce(() =>
        failure === 'failed'
          ? Promise.reject(new Error('Unavailable'))
          : new Promise((resolve) => {
              finish = resolve
            }),
      )
      room.open()
      await flushPromises()
      const firstSignal = vi.mocked(recentTwitchMessages).mock.calls[0][3]
      room.selection.blur()
      if (failure === 'closed') {
        expect(firstSignal.aborted).toBe(true)
        finish([])
      }
      await vi.advanceTimersByTimeAsync(30_000)
      room.open()
      await flushPromises()
      await vi.advanceTimersByTimeAsync(1000)
      expect(room.selection.current.value!.conversation.messages.map((line) => line.id)).toEqual([
        'backfill-1',
      ])
    } finally {
      room.scope.stop()
      vi.useRealTimers()
    }
  },
)

test('Twitch recovery respects history consent even after reopening', async () => {
  vi.useFakeTimers()
  const room = workspace('twitch', 'guest', false)
  try {
    room.open()
    await flushPromises()
    room.selection.blur()
    await vi.advanceTimersByTimeAsync(60_000)
    room.open()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(recentTwitchMessages).not.toHaveBeenCalled()
  } finally {
    room.scope.stop()
    vi.useRealTimers()
  }
})

test('a kept Twitch reader backfills before the new join time after a network reconnect', async () => {
  vi.useFakeTimers()
  const room = workspace('twitch', 'viewer')
  try {
    room.open()
    await flushPromises()
    await vi.advanceTimersByTimeAsync(60 * 60_000)
    const joinedAt = Date.now()
    room.publish({ kind: 'joined' })
    await vi.advanceTimersByTimeAsync(1000)
    expect(vi.mocked(recentTwitchMessages).mock.calls[1][2]).toBe(joinedAt)
  } finally {
    room.scope.stop()
    vi.useRealTimers()
  }
})

test('late Kick history survives the display deadline, merges overlap and ignores retired readers', async () => {
  vi.useFakeTimers()
  const room = workspace('kick', 'viewer')
  try {
    room.deferKickHistory()
    room.open()
    await flushPromises()
    const retired = vi.mocked(invoke).mock.calls.find(([name]) => name === 'open_kick_channel')?.[1]
    const conversation = room.selection.current.value!.conversation
    room.publish({
      ...message('live'),
      historical: false,
      text: '@viewer',
      timestamp: new Date().toISOString(),
    })
    room.publish({ kind: 'delete', id: 'live', eventId: 'deleted-live' })
    await vi.advanceTimersByTimeAsync(10_000)
    expect(conversation.initialHistory).toBe('done')
    room.publish(message('older'))
    room.publish(message('live'))
    room.publish({ kind: 'history-ready' })
    expect(conversation.messages.map((line) => line.id)).toEqual(['live', 'older'])
    expect(conversation.messages[0]).toMatchObject({ text: '@viewer', deleted: true })
    vi.mocked(invoke).mockClear()
    room.selection.blur()
    room.open()
    await flushPromises()
    if (!retired || !('onUpdate' in retired) || !(retired.onUpdate instanceof Channel))
      throw new Error('Missing retired reader')
    retired.onUpdate.onmessage({ channel: 'pond', update: message('retired') })
    room.publish({ ...message('gap'), text: '@viewer earlier' })
    room.publish({ kind: 'history-ready' })
    expect(conversation.messages.map((line) => line.id)).toEqual(['live', 'older', 'gap'])
    expect(invoke).not.toHaveBeenCalledWith('play_mention_sound')
  } finally {
    room.scope.stop()
    vi.useRealTimers()
  }
})
