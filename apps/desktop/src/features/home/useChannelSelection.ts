import { invoke } from '@tauri-apps/api/core'
import { computed, onScopeDispose, shallowReactive, shallowRef, watch } from 'vue'
import type { Conversation } from '../chat/conversation'
import { isWhisperCommand } from '../whispers/whisperCommand'
import { createSendRate } from '../chat/sendRate'
import type { MessageVisibility } from '../chat/messageVisibility'
import { createRoomEmotes } from '../chat/roomEmotes'
import { createRecentChatHistory } from '../chat/recentChatHistory'
import { createEmoteUsage, type EmoteCounts } from '../chat/emoteUsage'
import type { ChannelAccess } from '../account/useTwitchAccount'
import { createChannelReader, type ChannelReader } from './channelReader'
import type { StreamEvent } from './channelStream'
import { isJoinedChannel, type ChannelProfile, type JoinedChannel } from './useJoinedChannels'

type Target = string | ChannelProfile

function applyChannelPreferences(conversation: Conversation, channel: JoinedChannel) {
  conversation.localSlowMode = !!channel.localSlowMode
  conversation.mentionSoundsMuted = !!channel.mentionSoundsMuted
}

function sameProfile(channel: ChannelProfile, target: ChannelProfile) {
  return (
    channel.login === target.login &&
    channel.displayName === target.displayName &&
    channel.avatarUrl === target.avatarUrl
  )
}

function canRetry(reader: ChannelReader) {
  return ['unavailable', 'unverified', 'not-found'].includes(reader.conversation.status)
}

function copyDraft(source: Conversation, destination: Conversation) {
  if (!source.draft && !source.replyParent) return

  destination.editDraft(source.draft)
  destination.setReply(source.replyParent)
}

export function useChannelSelection(
  refreshWorkspace: () => void,
  updateProfile: (membershipId: string, profile: ChannelProfile) => Promise<void>,
  savedEmoteCounts?: EmoteCounts,
  visible?: MessageVisibility,
  onStreamEvent?: (channel: JoinedChannel, event: StreamEvent) => void,
  kickVisible?: MessageVisibility,
  allowTwitchHistory?: () => boolean | Promise<boolean>,
) {
  const current = shallowRef<ChannelReader>()
  const joined = shallowReactive(new Map<string, ChannelReader>())
  const resting = shallowReactive(new Map<string, Conversation>())
  const unreadMemberships = computed(() => {
    const ids = new Set<string>()

    for (const [id, reader] of joined) {
      if (reader.conversation.unread) ids.add(id)
    }
    for (const [id, conversation] of resting) {
      if (conversation.unread) ids.add(id)
    }

    return ids
  })
  let listed = new Map<string, JoinedChannel>()
  const channelEmotes = createRoomEmotes()
  const emoteUsage = createEmoteUsage(savedEmoteCounts)
  const allowSend = createSendRate()
  const readHistory = createRecentChatHistory()
  let selectedKickChat: string | null = null
  let selectionUpdate = Promise.resolve()

  function syncKickSelection() {
    const reader = current.value
    const selection =
      !document.hidden && reader?.access.platform === 'kick' && reader.access.kind !== 'cached'
        ? reader.id
        : null
    if (selection === selectedKickChat) return

    selectedKickChat = selection
    selectionUpdate = selectionUpdate
      .then(() => invoke<void>('set_kick_chat_selection', { selection }))
      .catch(() => {})
  }
  watch(current, syncKickSelection, { flush: 'sync' })
  document.addEventListener('visibilitychange', syncKickSelection)

  function find(target: Target, access: ChannelAccess) {
    if (typeof target === 'object' && isJoinedChannel(target)) {
      return joined.get(target.membershipId)
    }

    // A typed login needs a fresh signed-in lookup. Its previous owner may still be joined.
    if (typeof target === 'string' && (access.kind !== 'guest' || access.platform === 'kick'))
      return

    return [...joined.values()].find(
      (reader) =>
        (reader.access.platform ?? 'twitch') === (access.platform ?? 'twitch') &&
        (typeof target === 'string'
          ? reader.channel?.login === target
          : reader.channel?.id === target.id),
    )
  }

  function rest(reader: ChannelReader) {
    const channel = reader.channel
    if (!channel || joined.get(channel.membershipId) !== reader) {
      reader.close()
      return
    }

    reader.close(true)
    joined.delete(channel.membershipId)
    resting.set(channel.membershipId, reader.conversation)
    reader.conversation.releaseRoomEmotes()
    channelEmotes.leave(channel.membershipId)
    if (reader.access.kind === 'viewer')
      onStreamEvent?.(channel, { kind: 'stream-watch', active: false })
  }

  function focus(reader?: ChannelReader) {
    const previous = current.value
    current.value = reader
    if (!previous || previous === reader) return

    const channel = previous.channel
    if (
      !channel ||
      joined.get(channel.membershipId) !== previous ||
      !(listed.get(channel.membershipId) ?? channel).keepConnection
    )
      rest(previous)
  }

  function closeAll() {
    current.value?.close()
    current.value = undefined
    syncKickSelection()
    document.removeEventListener('visibilitychange', syncKickSelection)

    for (const reader of joined.values()) reader.close()
    joined.clear()
    channelEmotes.close()
  }

  function attach(reader: ChannelReader, channel: JoinedChannel) {
    const existing = joined.get(channel.membershipId)

    if (existing === reader) return

    if (
      existing &&
      existing.channel?.login === channel.login &&
      reader.access.kind === 'viewer' &&
      ['joined', 'inaccessible', 'banned'].includes(existing.conversation.status)
    ) {
      // An exact lookup can resolve to an existing membership after a rename.
      // Keep its subscriptions, pending sends and any access decision for this viewer.
      existing.channel = channel
      existing.conversation.login = channel.login
      copyDraft(reader.conversation, existing.conversation)
      if (current.value === reader) current.value = existing
      reader.close()

      return
    }

    const previous = existing?.conversation ?? resting.get(channel.membershipId)
    if (previous) {
      existing?.close(existing.channel?.login !== channel.login)
      resting.delete(channel.membershipId)
      if (!previous.draft && !previous.replyParent) copyDraft(reader.conversation, previous)
      reader.resume(previous)
      if (existing && current.value === existing) current.value = reader
    }

    joined.set(channel.membershipId, reader)
  }

  function membershipSaved(reader?: ChannelReader) {
    if (reader?.channel) {
      const channel = reader.channel
      const saved = listed.get(channel.membershipId)
      attach(reader, channel)
      applyChannelPreferences(reader.conversation, saved ?? channel)

      if (saved && sameProfile(saved, channel)) return
    }

    refreshWorkspace()
  }

  function startReader(
    target: Target,
    access: ChannelAccess,
    show: boolean,
    conversation?: Conversation,
  ) {
    const membership =
      typeof target === 'object' && isJoinedChannel(target) ? target.membershipId : undefined
    if (membership) {
      conversation ??= resting.get(membership)
      resting.delete(membership)
    }
    const { reader, start } = createChannelReader(
      target,
      access,
      membershipSaved,
      channelEmotes.join,
      emoteUsage,
      allowSend,
      conversation,
      access.platform === 'kick' ? kickVisible : visible,
      (channel, event) => {
        if (joined.get(channel.membershipId) === reader) onStreamEvent?.(channel, event)
      },
      allowTwitchHistory,
      readHistory,
    )

    if (reader.channel && !joined.has(reader.channel.membershipId)) {
      joined.set(reader.channel.membershipId, reader)
    }

    if (reader.channel) {
      const saved = listed.get(reader.channel.membershipId) ?? reader.channel
      applyChannelPreferences(reader.conversation, saved)
    }

    if (show) focus(reader)

    start()
  }

  function open(target: Target, access: ChannelAccess) {
    const existing = find(target, access)

    if (!existing?.channel) {
      if (typeof target === 'object' && !isJoinedChannel(target)) {
        const profile = target
        const saved = Array.from(listed.values()).find(
          (channel) =>
            channel.id === profile.id &&
            (channel.platform ?? 'twitch') === (profile.platform ?? 'twitch'),
        )
        if (saved) target = { ...saved, ...profile }
      }
      startReader(target, access, true)

      return
    }

    const searchResult = typeof target === 'object' && !isJoinedChannel(target) ? target : undefined
    const saved = searchResult ? { ...existing.channel, ...searchResult } : existing.channel

    const renamed = saved.login !== existing.channel.login
    if (access.kind !== 'cached' && (canRetry(existing) || renamed)) {
      existing.close(renamed)
      joined.delete(saved.membershipId)
      startReader(saved, access, true, existing.conversation)
    } else {
      focus(existing)
      channelEmotes.revisit(saved.membershipId)

      if (searchResult && !sameProfile(existing.channel, searchResult)) {
        void updateProfile(saved.membershipId, searchResult)
      }
    }
  }

  function syncJoinedChannels(
    saved: JoinedChannel[],
    twitchAccess: ChannelAccess,
    kickAccess: ChannelAccess,
  ) {
    const memberships = new Map(saved.map((channel) => [channel.membershipId, channel]))
    let activeRemoved = false

    // A just-resolved room can arrive before the workspace read that includes it.
    for (const id of listed.keys()) {
      if (memberships.has(id)) continue

      const reader = joined.get(id)
      reader?.close()
      joined.delete(id)
      resting.get(id)?.disconnect()
      resting.delete(id)
      channelEmotes.leave(id)

      if (current.value?.channel?.membershipId === id) {
        focus()
        activeRemoved = true
      }
    }

    listed = memberships

    for (const channel of saved) {
      const access = channel.platform === 'kick' ? kickAccess : twitchAccess
      const reader = joined.get(channel.membershipId)

      if (!reader) {
        if (channel.keepConnection && access.kind !== 'cached') startReader(channel, access, false)
      } else if (reader !== current.value && !channel.keepConnection) {
        rest(reader)
      } else {
        applyChannelPreferences(reader.conversation, channel)

        if (reader.channel && !sameProfile(reader.channel, channel)) {
          if (reader.channel.login !== channel.login && access.kind !== 'cached') {
            reader.close(true)
            joined.delete(channel.membershipId)
            startReader(channel, access, reader === current.value, reader.conversation)
            continue
          }
          reader.channel = channel
          reader.conversation.login = channel.login
        }
      }
    }

    return activeRemoved
  }

  function replaceReaders(access: ChannelAccess, previous: ChannelAccess) {
    const selected = current.value
    const platform = access.platform ?? 'twitch'
    const belongs = (reader: ChannelReader) => (reader.access.platform ?? 'twitch') === platform
    const readers = new Set([...joined.values()].filter(belongs))

    if (selected && belongs(selected)) readers.add(selected)

    for (const reader of readers) {
      reader.close()
      if (reader.channel) joined.delete(reader.channel.membershipId)
    }
    for (const [membership, conversation] of resting) {
      if ((listed.get(membership)?.platform ?? 'twitch') !== platform) continue
      conversation.disconnect()
      if (
        platform === 'twitch' &&
        previous.kind === 'viewer' &&
        isWhisperCommand(conversation.draft)
      )
        conversation.discardDraft()
    }

    for (const reader of readers) {
      if (
        platform === 'twitch' &&
        reader.access.kind === 'viewer' &&
        isWhisperCommand(reader.conversation.draft)
      )
        reader.conversation.discardDraft()
      startReader(reader.channel ?? reader.target, access, reader === selected, reader.conversation)
    }
  }

  onScopeDispose(closeAll)

  return {
    current,
    unreadMemberships,
    open,
    blur: () => focus(),
    syncJoinedChannels,
    replaceReaders,
  }
}
