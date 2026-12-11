import { Channel, invoke } from '@tauri-apps/api/core'
import { shallowReactive } from 'vue'
import type { ChannelAccess } from '../account/useTwitchAccount'
import type { MessageVisibility } from '../chat/messageVisibility'
import { incomingViewerMention } from '../chat/viewerMention'
import type { RoomEmotes } from '../chat/roomEmotes'
import { encodeKickEmotes } from '../chat/kickEmotes'
import type { createRecentChatHistory } from '../chat/recentChatHistory'
import type { EmoteCounts, EmoteUsage } from '../chat/emoteUsage'
import {
  createConversation,
  type ChatUpdate,
  type Conversation,
  type SendMode,
  type SendOutcome,
} from '../chat/conversation'
import type { createSendRate } from '../chat/sendRate'
import { isJoinedChannel, type ChannelProfile, type JoinedChannel } from './useJoinedChannels'
import type { StreamEvent } from './channelStream'

type ChannelUpdate =
  | ChatUpdate
  | StreamEvent
  | { kind: 'channel-resolved'; channel: JoinedChannel }
  | { kind: 'kick-reception'; reason: string | null }
  | { kind: 'history-ready' }

export interface ChannelReader {
  id: string
  target: string | ChannelProfile
  access: ChannelAccess
  channel?: JoinedChannel
  conversation: Conversation
  resume(conversation: Conversation): void
  close(resting?: boolean): void
}

export function createChannelReader(
  target: string | ChannelProfile,
  access: ChannelAccess,
  onMembershipSaved: (reader?: ChannelReader) => void,
  channelEmotes: (channel: JoinedChannel) => RoomEmotes,
  emoteUsage: EmoteUsage,
  allowSend: ReturnType<typeof createSendRate>,
  existing?: Conversation,
  visible?: MessageVisibility,
  onStreamEvent?: (channel: JoinedChannel, event: StreamEvent) => void,
  allowTwitchHistory?: () => boolean | Promise<boolean>,
  readHistory?: ReturnType<typeof createRecentChatHistory>,
) {
  const profile = typeof target === 'object' ? target : undefined
  const saved = profile && isJoinedChannel(profile) ? profile : undefined
  const login = typeof target === 'string' ? target : target.login
  const kick = access.platform === 'kick'
  const id = crypto.randomUUID()
  const sender = access.kind === 'viewer' ? send : undefined
  const mentionsViewer = incomingViewerMention(access)
  const conversation = existing ?? createConversation(login, sender, emoteUsage, visible)
  const permission = {
    owner: `${access.platform ?? 'twitch'}:${access.kind}:${access.kind === 'viewer' ? access.viewerId : ''}:${access.kind === 'cached' ? '' : access.generation}`,
    retry:
      !kick && access.kind === 'viewer'
        ? () => invoke<void>('retry_chat_sending', { selection: id })
        : undefined,
  }
  conversation.connect(sender, permission)

  let closed = false
  let pendingRequest: Promise<unknown> | undefined
  let verified = false
  let historyRead:
    | { owner: Conversation; controller: AbortController; timeout: number; initial: boolean }
    | undefined
  const reader = shallowReactive<ChannelReader>({
    id,
    target,
    access,
    channel: saved,
    conversation,
    resume,
    close,
  })

  async function send(
    text: string,
    replyParentMessageId: string | undefined,
    mode: SendMode,
  ): Promise<SendOutcome> {
    if (access.kind !== 'viewer') return { kind: 'unknown' }
    if (!kick && !allowSend(access.viewerId, reader.channel?.id ?? login, mode)) {
      return { kind: 'cooldown', reason: 'Twitch chat rate limit. Please wait a moment.' }
    }

    const encoded = kick ? encodeKickEmotes(text, reader.conversation.draftEmotes.find) : undefined
    const names = reader.conversation.emoteNamesForSend(text)
    const request = invoke<SendOutcome & { emoteUsage?: EmoteCounts }>(
      kick ? 'send_kick_chat_message' : 'send_chat_message',
      {
        selection: id,
        ...(kick && { viewerId: access.viewerId }),
        text: encoded?.content ?? text,
        replyParentMessageId,
        ...(Array.isArray(names) && names.length ? { emoteNames: names } : {}),
      },
    )

    pendingRequest = request
    try {
      const result = await request

      if (kick && result.kind === 'unknown')
        return {
          kind: 'rejected',
          reason: "Kick didn't confirm delivery. Check chat before sending again.",
        }
      if (result.kind !== 'accepted' && result.kind !== 'delivered-after-close') return result

      const { emoteUsage: totals, ...receipt } = result

      if (totals) emoteUsage.apply(totals)
      if (!Array.isArray(names)) void names.then(emoteUsage.recordAfterLookup)

      if (encoded && receipt.kind === 'accepted')
        return { ...receipt, fragments: encoded.fragments }
      return receipt
    } catch (reason) {
      if (kick && typeof reason === 'string') return { kind: 'rejected', reason }
      throw reason
    } finally {
      pendingRequest = undefined
    }
  }

  function resume(previous: Conversation) {
    previous.connect(sender, permission)
    reader.conversation = previous
  }

  function close(resting = false) {
    if (closed) return

    closed = true
    finishHistory()
    reader.conversation.disconnect(resting)

    if (access.kind === 'cached') return

    const closeNative = () =>
      invoke(kick ? 'close_kick_channel' : 'close_channel', { selection: id }).catch(() => {})

    // Ignore incoming events immediately. A dispatched send still needs its native receipt.
    if (resting && pendingRequest) void pendingRequest.then(closeNative, closeNative)
    else void closeNative()
  }

  function start() {
    if (access.kind === 'cached') {
      conversation.receive({ kind: 'paused' })

      return
    }

    const onUpdate = new Channel<{ channel: string; update: ChannelUpdate }>(
      ({ channel, update }) => {
        if (channel !== login) return

        if (update.kind === 'channel-resolved') {
          if (!closed) {
            reader.channel = update.channel
            verified = true
          }

          // A join can finish on disk before the viewer closes its pane.
          if (kick || access.kind !== 'guest' || !saved)
            onMembershipSaved(closed ? undefined : reader)
          if (!closed) {
            reader.conversation.login = update.channel.login
            void reader.conversation.bindEmotes(channelEmotes(update.channel))
          }
        } else if (!closed) {
          if (update.kind === 'history-ready') {
            finishHistory()
            return
          }
          if (update.kind === 'kick-reception') return
          if (update.kind === 'stream-watch' || update.kind === 'stream-online') {
            if (reader.channel && access.kind === 'viewer') onStreamEvent?.(reader.channel, update)

            return
          }
          if (
            reader.channel &&
            (update.kind === 'inaccessible' ||
              update.kind === 'unverified' ||
              update.kind === 'not-found' ||
              update.kind === 'unavailable')
          ) {
            onStreamEvent?.(reader.channel, { kind: 'stream-watch', active: false })
          }
          if (access.kind === 'guest' && !verified && update.kind === 'joined') return

          const fromViewer =
            access.kind === 'viewer' &&
            update.kind === 'message' &&
            update.senderId === access.viewerId
          const arrived = reader.conversation.receive(update, fromViewer)
          if (update.kind === 'joined' || update.kind === 'read-only') void fillHistory(Date.now())

          if (!arrived || !reader.channel || reader.conversation.mentionSoundsMuted) return

          if (mentionsViewer?.(arrived)) {
            void invoke('play_mention_sound').catch(() => {})
          }
        }
      },
    )

    const command = kick
      ? 'open_kick_channel'
      : access.kind === 'guest'
        ? 'open_guest_channel'
        : 'open_channel'
    void invoke(command, {
      selection: id,
      login,
      generation: access.generation,
      viewerId: access.kind === 'viewer' ? access.viewerId : undefined,
      broadcasterId: profile?.id,
      membershipId: saved?.membershipId,
      onUpdate,
    }).catch(() => {
      if (!closed)
        reader.conversation.receive({
          kind: access.kind === 'guest' ? 'unverified' : 'unavailable',
        })
    })
  }

  async function fillHistory(before: number) {
    const channel = reader.channel
    const owner = reader.conversation
    const allowed = kick || allowTwitchHistory?.()
    if (!channel || !allowed || historyRead) return

    const initial = owner.beginInitialHistory()
    const controller = new AbortController()
    const releaseInitialHistory = () => {
      if (initial && owner.initialHistory === 'loading') owner.finishInitialHistory()
    }
    const timeout = window.setTimeout(releaseInitialHistory, 3000)
    historyRead = { owner, controller, timeout, initial }
    if (kick) return

    const { signal } = controller
    const consent = await allowed
    if (signal.aborted) return
    if (!consent || owner.status !== 'joined') {
      finishHistory()
      return
    }

    const lines = await readHistory?.(channel.login, channel.id, before, signal, initial).catch(
      () => [],
    )
    if (closed || signal.aborted) return

    if (reader.conversation.status === 'joined') {
      for (const { update, deleted } of lines ?? []) {
        reader.conversation.receive({
          ...update,
          historical: true,
          ...(update.kind === 'message' && deleted ? { deleted: true as const } : {}),
        })
      }
    }
    finishHistory()
  }

  function finishHistory() {
    if (!historyRead) return

    const { owner, controller, timeout, initial } = historyRead
    historyRead = undefined
    window.clearTimeout(timeout)
    controller.abort()
    if (initial && owner.initialHistory === 'loading') owner.finishInitialHistory()
  }

  return { reader, start }
}
