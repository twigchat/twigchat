import { computed, reactive, ref, shallowReactive, shallowRef } from 'vue'
import { createHistory, historyLimit, type EmoteSnapshot } from './history'
import { recentChatters } from './recentChatters'
import type { MessageVisibility } from './messageVisibility'
import {
  draftText,
  eligibleEmoteNames,
  matchingWords,
  resolveDraftText,
  type DraftPart,
} from './draft'
import { sentDraftArtwork } from './draftArtwork'
import { draftCatalogue } from './draftEmotes'
import { createEmoteUsage } from './emoteUsage'
import type { EmoteFragment, MessageFragment } from './messageFragment'
import type { RoomEmotes } from './roomEmotes'
import { resolveMessageEmotes, type Catalogue, type FindEmote } from './publicEmotes'
import type { ViewerSevenTv } from './usePersonalSevenTv'

export type MessageHighlight = 'first-message' | 'channel-points'

export interface TwitchMessage {
  historical?: boolean
  deleted?: true
  id: string
  senderId: string
  senderName: string
  senderLogin?: string
  mentionedUserIds?: readonly string[]
  senderColor?: string
  action?: boolean
  senderAvatarUrl?: string
  kickBadges?: readonly { kind: string; text: string; count?: number }[]
  badges?: readonly string[]
  highlight?: MessageHighlight
  text: string
  notice?: string
  noticeChatters?: readonly NoticeChatter[]
  replyParent?: ReplyParent
  fragments?: readonly MessageFragment[]
  timestamp: string
}

export type Chatter = Pick<
  TwitchMessage,
  'senderId' | 'senderName' | 'senderLogin' | 'senderAvatarUrl'
>

export type NoticeChatter = Chatter & { startsNotice?: boolean }
export type ChatNotice = Pick<
  TwitchMessage,
  'id' | 'text' | 'timestamp' | 'historical' | 'notice' | 'noticeChatters'
>

export type ReplyParent = Pick<TwitchMessage, 'id' | 'senderName' | 'text'> & {
  senderId?: string
  threadId?: string
}

export interface ChatLine extends TwitchMessage {
  system?: true
  own?: true
}

export interface ReadingPosition {
  anchor?: { id: string; offset: number }
  rowsCleared: boolean
}

type Access =
  | 'joined'
  | 'not-found'
  | 'inaccessible'
  | 'banned'
  | 'unavailable'
  | 'unverified'
  | 'paused'

export type ChatUpdate =
  | { kind: Access }
  | { kind: 'sending-ready' }
  | { kind: 'read-only'; reason: 'banned' | 'restricted' }
  | ({ kind: 'message' } & TwitchMessage)
  | { kind: 'message-highlight'; id: string; highlight: MessageHighlight }
  | ({ kind: 'notice' } & ChatNotice)
  | { kind: 'delete'; eventId: string; id: string }
  | {
      kind: 'clear-sender'
      eventId: string
      senderId: string
      timestamp: string
      notice?: { text: string; exact: boolean; name?: string; login?: string }
    }
  | { kind: 'clear'; eventId: string; timestamp: string }

export type SendOutcome =
  | ({ kind: 'accepted' } & Omit<TwitchMessage, 'timestamp'>)
  | { kind: 'delivered-after-close'; id: string }
  | { kind: 'rejected' | 'held' | 'banned' | 'cooldown'; reason: string }
  | { kind: 'unknown' }

export type SendMode = 'once' | 'keep-draft' | 'repeat'
type Sender = (
  text: string,
  replyParentMessageId: string | undefined,
  mode: SendMode,
) => Promise<SendOutcome>
type ChatView = 'away' | 'latest' | 'history'
type InitialEmotes = EmoteSnapshot & { ready: Promise<FindEmote> }

export function createConversation(
  login: string,
  initialSender?: Sender,
  usage = createEmoteUsage(),
  visible?: MessageVisibility,
) {
  const unread = ref(false)
  const readingPosition = shallowReactive<ReadingPosition>({ rowsCleared: false })
  let view: ChatView = 'away'
  const history = createHistory(() => {
    if (view !== 'latest') unread.value = true
  }, visible)

  const status = ref<Access | 'joining'>('joining')
  const initialHistory = ref<'loading' | 'artwork' | 'done'>()
  const sender = ref(initialSender)
  const sendingRestriction = ref<'banned' | 'restricted'>()
  let sendingOwner: string | undefined
  const retrySendingRequest = shallowRef<() => Promise<void>>()
  const retryingSending = ref(false)
  const banned = computed(() => status.value === 'banned' || sendingRestriction.value === 'banned')
  const restricted = computed(() => banned.value || !!sendingRestriction.value)
  const readOnly = computed(() => !sender.value || !!sendingRestriction.value)
  const draftParts = shallowRef<readonly DraftPart[]>([])
  const sentDrafts: string[] = []
  let sentDraftIndex: number | undefined
  let unsentDraft: readonly DraftPart[] = []
  const draftCaret = ref<number>()
  const replyParent = shallowRef<ReplyParent>()
  const draft = computed(() => draftText(draftParts.value))
  const pending = shallowRef<{ restoreDraft: () => void }>()
  const notice = ref('')
  let restrictionFeedback: string | undefined
  const canSend = computed(
    () => !readOnly.value && status.value === 'joined' && !pending.value && !!draft.value.trim(),
  )
  let revision = 0
  const emotes = shallowRef<RoomEmotes>()
  const viewerTwitch = shallowRef<ReadonlyMap<string, EmoteFragment>>()
  const personalSevenTv = shallowRef<ViewerSevenTv>()
  let pendingTwitch: Promise<ReadonlyMap<string, EmoteFragment> | undefined> | undefined
  const awaitingInitial = shallowRef<InitialEmotes>()

  async function bindEmotes(room: RoomEmotes) {
    if (emotes.value === room) return

    emotes.value = room
    const pendingSnapshot: InitialEmotes = {
      ready: room.initial((find) => {
        if (room === emotes.value && room.active())
          history.resolveInitialSnapshot(pendingSnapshot, find, false)
      }),
    }
    awaitingInitial.value = pendingSnapshot
    const find = await pendingSnapshot.ready

    if (room !== emotes.value || !room.active()) return

    history.resolveInitialSnapshot(pendingSnapshot, find)
    awaitingInitial.value = undefined
  }

  function snapshot() {
    return awaitingInitial.value ?? (emotes.value && { find: emotes.value.current() })
  }

  function markRead() {
    unread.value = false
  }

  function setView(next: ChatView) {
    history.setDisplaying(next !== 'away')
    if (next === 'latest') markRead()

    view = next
  }

  function updateDraft(parts: readonly DraftPart[]) {
    if (restricted.value) return

    sentDraftIndex = undefined
    unsentDraft = []
    revision++
    draftParts.value = parts
  }

  function recallDraft(step: -1 | 1, atFirstLine: boolean) {
    if (restricted.value) return false

    const index = sentDraftIndex ?? sentDrafts.length
    const next = index + step
    if (next < 0 || next > sentDrafts.length) return sentDraftIndex !== undefined

    if (sentDraftIndex === undefined) {
      if (!atFirstLine) return false

      unsentDraft = draftParts.value
    }
    const remembered = sentDrafts[next]
    draftParts.value =
      remembered === undefined ? unsentDraft : resolveDraftText(remembered, draftEmotes.value)
    sentDraftIndex = remembered === undefined ? undefined : next
    if (remembered === undefined) unsentDraft = []
    draftCaret.value = draft.value.length
    revision++
    return true
  }

  function editDraft(text: string) {
    draftCaret.value = undefined
    updateDraft(
      resolveDraftText(text, draftEmotes.value).map((part) =>
        typeof part === 'string' ? part : { text: part.text },
      ),
    )
  }

  function discardDraft() {
    sentDraftIndex = undefined
    unsentDraft = []
    revision++
    draftParts.value = []
    draftCaret.value = undefined
  }

  function setReply(parent?: ReplyParent) {
    if ((parent && restricted.value) || replyParent.value?.id === parent?.id) return

    revision++
    const source = parent && history.messageById(parent.id)?.replyParent
    const threadId = source?.threadId || source?.id || parent?.threadId || parent?.id
    history.selectThread(threadId)
    replyParent.value = parent && {
      threadId,
      id: parent.id,
      senderName: parent.senderName,
      text: parent.text,
    }
  }

  function setViewerEmotes(catalogue: ReadonlyMap<string, EmoteFragment> | undefined) {
    viewerTwitch.value = catalogue
    pendingTwitch = undefined
  }

  function loadingViewerEmotes(result: Promise<ReadonlyMap<string, EmoteFragment>>) {
    pendingTwitch = result.catch(() => undefined)
  }

  // Capture these providers before dispatch. A later room or viewer has a different catalogue.
  function emoteNamesForSend(text: string) {
    const find = emotes.value?.current()
    const initialPublic = awaitingInitial.value?.ready
    const viewer = viewerTwitch.value
    const lookup = viewer ? undefined : pendingTwitch
    const sevenTv = personalSevenTv.value?.snapshot()
    const loadingSevenTv = personalSevenTv.value?.pending()
    const kickDefaults = emotes.value?.kickDefaults?.snapshot()
    const names = (
      publicEmote?: FindEmote,
      twitchEmotes?: ReadonlyMap<string, EmoteFragment>,
      personalSet?: Catalogue,
    ) =>
      eligibleEmoteNames(
        text,
        (name) =>
          !!(
            kickDefaults?.get(name) ||
            personalSet?.get(name) ||
            publicEmote?.(name) ||
            twitchEmotes?.has(name)
          ),
      )

    if (!initialPublic && !lookup && !loadingSevenTv) return names(find, viewer, sevenTv)

    return Promise.all([initialPublic ?? find, lookup ?? viewer, loadingSevenTv ?? sevenTv]).then(
      ([publicEmote, twitchEmotes, personalSet]) => names(publicEmote, twitchEmotes, personalSet),
    )
  }

  const draftEmotes = computed(() =>
    draftCatalogue(usage, emotes.value, viewerTwitch.value, personalSevenTv.value?.snapshot()),
  )

  function endSend() {
    history.endSend()
    pending.value = undefined
  }

  function prepareSend() {
    const send = sender.value

    if (!send || !canSend.value) return

    const submitted = { text: draft.value, replyParent: replyParent.value, revision }
    return async (mode: SendMode) => {
      if (sender.value !== send || revision !== submitted.revision || !canSend.value) return false

      return dispatch(send, submitted, mode)
    }
  }

  async function dispatch(
    send: Sender,
    submitted: { text: string; replyParent?: ReplyParent; revision: number },
    mode: SendMode,
  ) {
    if (mode !== 'repeat') notice.value = ''
    const catalogue = draftEmotes.value
    const submittedArtwork = new Map(
      Array.from(
        matchingWords(submitted.text, catalogue.find),
        ({ name, match }) => [name, sentDraftArtwork(match)] as const,
      ),
    )
    const previousDraft =
      mode === 'once'
        ? { parts: draftParts.value, caret: draftCaret.value ?? submitted.text.length }
        : undefined
    if (previousDraft) editDraft('')
    const clearedDraft = draftParts.value
    const attempt = {
      restoreDraft() {
        if (!previousDraft || draftParts.value !== clearedDraft) return

        revision++
        draftParts.value = previousDraft.parts
        draftCaret.value = previousDraft.caret
      },
    }
    pending.value = attempt
    let delivered = false
    const personal = personalSevenTv.value?.forSend(submitted.text)
    const sentSnapshot = snapshot()
    history.beginSend()

    try {
      const result = await send(submitted.text, submitted.replyParent?.id, mode)
      delivered = result.kind === 'accepted' || result.kind === 'delivered-after-close'

      if (result.kind === 'accepted' && submittedArtwork.size)
        history.rememberSentArtwork(result.id, {
          viewerId: result.senderId,
          emotes: submittedArtwork,
        })
      else if (personal && result.kind === 'delivered-after-close')
        history.rememberSentArtwork(result.id, personal)

      if (pending.value !== attempt) return false

      if (result.kind === 'banned') {
        receive({ kind: 'banned' })
        if (banned.value)
          showRestrictionNotice(
            result.reason +
              (sendingRestriction.value && status.value === 'joined'
                ? ' You can still read chat.'
                : ''),
          )

        return false
      }

      if (status.value !== 'joined' && status.value !== 'joining') return false

      notice.value = 'reason' in result ? result.reason : ''

      if (result.kind === 'accepted') {
        if (sentDrafts.at(-1) !== submitted.text) sentDrafts.push(submitted.text)
        if (sentDrafts.length > historyLimit) {
          sentDrafts.shift()
          if (sentDraftIndex !== undefined) sentDraftIndex = Math.max(0, sentDraftIndex - 1)
        }
        history.confirm(
          {
            ...result,
            own: true,
            replyParent: submitted.replyParent,
            timestamp: new Date().toISOString(),
          },
          sentSnapshot,
        )

        return true
      }

      return result.kind === 'cooldown'
    } catch {
      // The request may already have reached Twitch. Only a new click can retry it.
      if (pending.value === attempt) notice.value = ''
    } finally {
      if (pending.value === attempt) {
        if (!delivered) attempt.restoreDraft()
        endSend()
      }
    }

    return false
  }

  function receive(update: ChatUpdate, fromViewer = false) {
    if (update.kind === 'sending-ready') {
      if (status.value === 'joined' && sender.value) clearSendingRestriction()
      return
    }
    if (update.kind === 'read-only') {
      if (!['joining', 'joined', 'banned', 'inaccessible'].includes(status.value)) return
      status.value = 'joined'
      sendingRestriction.value = update.reason
      showRestrictionNotice(
        update.reason === 'banned'
          ? "You're banned from sending in this channel. You can still read chat."
          : "Twitch hasn't granted this account chat access. You can still read chat.",
      )
      return
    }
    if (update.kind === 'banned' && sendingRestriction.value && status.value === 'joined') {
      sendingRestriction.value = 'banned'
      showRestrictionNotice("You're banned from sending in this channel. You can still read chat.")
      return
    }
    if (status.value !== 'joined' && status.value !== 'joining') return
    if (
      readOnly.value &&
      status.value === 'joining' &&
      (update.kind === 'message' || update.kind === 'notice' || 'eventId' in update)
    )
      return

    if (update.kind === 'message') {
      const line = fromViewer ? { ...update, own: true as const } : update
      return history.deliver(line, snapshot(), emotes.value?.forSender(update.senderId))
    } else if (update.kind === 'notice') {
      history.notice(update)
    } else if (update.kind === 'message-highlight') {
      history.highlight(update.id, update.highlight)
    } else if ('eventId' in update) {
      const rowsCleared = history.moderate(update)

      if (rowsCleared && readingPosition.anchor) readingPosition.rowsCleared = true
    } else {
      // Only a newly verified reader's unrestricted snapshot clears a retained
      // restriction. A late Joined on the current reader must not unlock it.
      if (update.kind === 'joined' && status.value === 'joining') clearSendingRestriction()
      status.value = update.kind
      if (update.kind === 'banned') sendingRestriction.value = 'banned'

      if (update.kind === 'inaccessible') notice.value = "This channel's chat is inaccessible."
      else if (update.kind !== 'joined') notice.value = ''
    }
  }

  function showRestrictionNotice(text: string) {
    restrictionFeedback = text
    notice.value = text
  }

  function clearSendingRestriction() {
    sendingRestriction.value = undefined
    if (notice.value === restrictionFeedback) notice.value = ''
    restrictionFeedback = undefined
  }

  function connect(
    nextSender?: Sender,
    permission?: { owner: string; retry?: () => Promise<void> },
  ) {
    sender.value = nextSender
    if (sendingOwner !== permission?.owner) {
      clearSendingRestriction()
      retryingSending.value = false
    }
    sendingOwner = permission?.owner
    if (retrySendingRequest.value !== permission?.retry) retryingSending.value = false
    retrySendingRequest.value = permission?.retry
    status.value = 'joining'
  }

  async function retrySending() {
    if (
      !retrySendingRequest.value ||
      !restricted.value ||
      status.value !== 'joined' ||
      pending.value ||
      retryingSending.value
    )
      return
    retryingSending.value = true
    const request = retrySendingRequest.value
    const owner = sendingOwner
    try {
      await request()
    } catch {
      if (sendingOwner === owner && retrySendingRequest.value === request)
        showRestrictionNotice("Couldn't retry sending. Wait for chat to reconnect and try again.")
    } finally {
      if (sendingOwner === owner && retrySendingRequest.value === request)
        retryingSending.value = false
    }
  }

  function disconnect(resting = false) {
    if (!resting) {
      pending.value?.restoreDraft()
      endSend()
      notice.value = ''
    }
    sender.value = undefined
  }

  return reactive({
    key: Symbol(login),
    login,
    status,
    initialHistory,
    initialEmotesPending: computed(() => !!awaitingInitial.value),
    beginInitialHistory() {
      if (initialHistory.value || history.messages.value.length) return false

      initialHistory.value = 'loading'
      return true
    },
    finishInitialHistory() {
      initialHistory.value = history.messages.value.some((line) => line.historical)
        ? 'artwork'
        : 'done'
    },
    revealInitialHistory() {
      history.freezeInitialArtwork()
      initialHistory.value = 'done'
    },
    messages: history.messages,
    threadMessages: history.threadMessages,
    holdReading: history.holdReading,
    present: history.present,
    awaitingEcho: history.awaitingEcho,
    archivedMessage(line: ChatLine) {
      const retained = history.messageById(line.id)
      if (retained) return retained

      const find = emotes.value?.current()
      return find ? resolveMessageEmotes(line, find) : line
    },
    localSlowMode: history.localSlowMode,
    mentionSoundsMuted: false,
    suggestMentions: (prefix: string, kick = false) =>
      recentChatters(history.messages.value, prefix, kick),
    unread,
    markRead,
    setView,
    readingPosition,
    bindEmotes,
    releaseRoomEmotes() {
      if (awaitingInitial.value && emotes.value)
        history.resolveInitialSnapshot(awaitingInitial.value, emotes.value.current())
      awaitingInitial.value = undefined
      emotes.value = undefined
    },
    draft,
    draftParts,
    draftCaret,
    replyParent,
    setReply,
    updateDraft,
    recallDraft,
    draftEmotes,
    setViewerEmotes,
    setPersonalSevenTv: (source?: ViewerSevenTv) => {
      personalSevenTv.value = source
    },
    loadingViewerEmotes,
    emoteNamesForSend,
    notice,
    canSend,
    sending: computed(() => !!pending.value),
    readOnly,
    restricted,
    retrySending,
    sendingRetryAvailable: computed(
      () =>
        !!retrySendingRequest.value &&
        restricted.value &&
        status.value === 'joined' &&
        !pending.value &&
        !retryingSending.value,
    ),
    connect,
    disconnect,
    editDraft,
    discardDraft,
    prepareSend,
    receive,
  })
}

export type Conversation = ReturnType<typeof createConversation>
export type ChannelHistory = Pick<
  Conversation,
  | 'login'
  | 'archivedMessage'
  | 'holdReading'
  | 'present'
  | 'awaitingEcho'
  | 'initialHistory'
  | 'initialEmotesPending'
  | 'revealInitialHistory'
>
