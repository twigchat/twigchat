import { computed, ref, shallowReactive } from 'vue'
import type { ChatLine, ChatNotice, ChatUpdate, MessageHighlight } from './conversation'
import { ClearTimes, eventTime } from './moderation'
import type { MessageVisibility } from './messageVisibility'
import { createSenderRepeats } from './localSlowMode'
import { resolveMessageEmotes, type FindEmote, type SentEmotes } from './publicEmotes'

export const historyLimit = 300
const replayLimit = 4096

type Moderation = Extract<ChatUpdate, { eventId: string }>
type Retirement = 'removed' | bigint

export interface EmoteSnapshot {
  find?: FindEmote
  pending?: boolean
}

export function createHistory(onNewMessage?: () => void, visible?: MessageVisibility) {
  const rows = shallowReactive(new Map<string, ChatLine>())
  const timelineIds = shallowReactive(new Set<string>())
  const threadIds = shallowReactive(new Set<string>())
  let threadRoot: string | undefined
  const recent = new Set<string>()
  const awaitingDisplay = new Set<string>()
  let tailId: string | undefined
  let displaying = false
  let reading = new Set<string>()
  const provisional = new Set<string>()
  const senderColors = new Map<string, { color?: string; timestamp: bigint }>()
  // IRC metadata and EventSub messages can arrive in either order.
  const highlights = new Map<string, MessageHighlight>()
  // A receipt can outlive its reader or arrive before an out-of-order moderation event.
  const sentArtwork = new Map<string, SentEmotes>()
  // Only rows awaiting their first catalogue or Twitch echo need to retain a snapshot.
  const awaiting = new Map<string, EmoteSnapshot>()
  const retired = new Map<string, Retirement>()
  const clears = new ClearTimes(replayLimit)
  const moderationNotices = new Map<string, { senderId: string; time: number; exact: boolean }>()
  const seenModeration = new Set<string>()
  const localSlowMode = ref(false)
  const repeats = createSenderRepeats()
  const shown = (line: ChatLine) =>
    line.system ||
    ((!visible || visible(line)) &&
      (line.own || !localSlowMode.value || !repeats.isRepeat(line.id)))
  const messages = computed(() => Array.from(timelineIds, (id) => rows.get(id)!).filter(shown))
  const rootOf = (line: ChatLine) => line.replyParent?.threadId || line.replyParent?.id || line.id
  const threadMessages = computed(() =>
    Array.from(threadIds, (id) => rows.get(id)!)
      .filter(shown)
      .sort((a, b) => Date.parse(a.timestamp) - Date.parse(b.timestamp)),
  )
  let pending:
    | {
        removed: Set<string>
        clearedSenders: Set<string>
        withholdReceipt: boolean
      }
    | undefined

  function retire(id: string, cutoff: Retirement = 'removed') {
    const line = rows.get(id)

    if (line) repeats.forget(line)
    timelineIds.delete(id)
    threadIds.delete(id)
    rows.delete(id)
    awaitingDisplay.delete(id)
    recent.delete(id)
    reading.delete(id)
    provisional.delete(id)
    if (cutoff === 'removed') sentArtwork.delete(id)
    awaiting.delete(id)
    moderationNotices.delete(id)

    if (retired.get(id) !== 'removed') retired.set(id, cutoff)

    if (retired.size > replayLimit) retired.delete(retired.keys().next().value!)

    if (pending && cutoff === 'removed') {
      // A late receipt must still respect removals after the replay cache rotates.
      if (pending.removed.size < replayLimit) pending.removed.add(id)
      else pending.withholdReceipt = true
    }
  }

  function release(id: string) {
    if (recent.has(id) || reading.has(id)) return

    timelineIds.delete(id)
    if (!threadIds.has(id)) retire(id)
  }

  function selectThread(root?: string) {
    if (threadRoot === root) return

    const previous = [...threadIds]
    threadRoot = root
    threadIds.clear()
    if (root) {
      for (const id of timelineIds) {
        if (rootOf(rows.get(id)!) === root) threadIds.add(id)
      }
    }
    // Retain every received reply while its panel is open. Closing releases thread-only rows.
    for (const id of previous) release(id)
  }

  function append(line: ChatLine) {
    const parent = line.replyParent
    if (parent && !parent.threadId) {
      const previous = rows.get(parent.id)
      if (previous?.replyParent)
        line = { ...line, replyParent: { ...parent, threadId: rootOf(previous) } }
    }
    const added = !rows.has(line.id)
    if (!line.system && !line.historical) repeats.record(line)
    rows.set(line.id, line)
    if (rootOf(line) === threadRoot) threadIds.add(line.id)
    else threadIds.delete(line.id)

    if (added) {
      if (line.historical) {
        insertHistorical(timelineIds, line)
        insertHistorical(recent, line)
      } else {
        timelineIds.add(line.id)
        recent.add(line.id)
        tailId = line.id
      }
    }
    if (recent.size > historyLimit) {
      const oldest = recent.keys().next().value!
      recent.delete(oldest)
      release(oldest)
    }
    if (added && !line.historical && shown(line)) {
      if (displaying) awaitingDisplay.add(line.id)
      onNewMessage?.()
      return line
    }
  }

  function insertHistorical(ids: Set<string>, line: ChatLine) {
    const time = eventTime(line.timestamp)
    if (time === undefined) return

    const order = [...ids]
    const index = order.findIndex((id) => {
      const current = rows.get(id)!
      const at = eventTime(current.timestamp)
      return at !== undefined && (at > time || (at === time && !current.historical))
    })
    if (index < 0) {
      ids.add(line.id)
      return
    }

    for (const id of order.slice(index)) ids.delete(id)
    ids.add(line.id)
    for (const id of order.slice(index)) ids.add(id)
  }

  function holdReading(from?: string) {
    // Keep the older rows available while the reader moves within this window.
    if (from ? reading.has(from) : !reading.size) return

    const previous = reading

    if (from) {
      const ids = [...timelineIds]
      const index = ids.indexOf(from)

      if (index < 0) return

      const first = Math.max(0, Math.min(index - historyLimit / 2, ids.length - historyLimit))
      reading = new Set(ids.slice(first, first + historyLimit))
    } else reading = new Set()

    for (const id of previous) {
      release(id)
    }
  }

  function setDisplaying(active: boolean) {
    displaying = active
    if (!active) awaitingDisplay.clear()
  }

  function present(id: string, waitedForArtwork: boolean) {
    if (!awaitingDisplay.delete(id) || !waitedForArtwork || tailId === id) return

    if (timelineIds.delete(id)) {
      // A ready row may already be visible below this one. Reveal the late row at the tail.
      timelineIds.add(id)
      tailId = id
    }
  }

  function withHighlight(line: ChatLine, marker = highlights.get(line.id)): ChatLine {
    if (!marker || line.highlight === 'channel-points' || line.highlight === marker) return line

    return { ...line, highlight: marker }
  }

  function highlight(id: string, marker: MessageHighlight) {
    if (retired.get(id) === 'removed') return

    if (highlights.get(id) !== 'channel-points') highlights.set(id, marker)
    if (highlights.size > replayLimit) highlights.delete(highlights.keys().next().value!)

    const row = rows.get(id)
    if (row && !row.deleted && !row.system) rows.set(id, withHighlight(row))
  }

  function deliver(line: ChatLine, snapshot?: EmoteSnapshot, announced?: FindEmote) {
    line = withHighlight(line)
    const removal = retired.get(line.id)
    const previous = rows.get(line.id)

    if (removal === 'removed') return
    if (previous && !provisional.has(line.id)) {
      if (line.notice && !previous.notice)
        rows.set(line.id, { ...previous, notice: line.notice, noticeChatters: line.noticeChatters })
      return
    }

    const timestamp = eventTime(line.timestamp)

    if (timestamp === undefined) return

    if (
      !clears.allows(line.senderId, timestamp) ||
      (removal !== undefined && timestamp <= removal)
    ) {
      if (previous) retire(line.id)

      return
    }

    const color = senderColors.get(line.senderId)
    if (!color || timestamp >= color.timestamp) {
      senderColors.delete(line.senderId)
      senderColors.set(line.senderId, { color: line.senderColor, timestamp })
      if (senderColors.size > historyLimit) senderColors.delete(senderColors.keys().next().value!)
    }

    const artwork = sentArtwork.get(line.id)

    if (provisional.delete(line.id)) snapshot = awaiting.get(line.id)
    sentArtwork.delete(line.id)

    const find =
      artwork?.viewerId === line.senderId
        ? (name: string) => artwork.emotes.get(name) ?? announced?.(name)
        : announced

    if (find) line = resolveMessageEmotes(line, find)

    const rendered = snapshot?.find ? resolveMessageEmotes(line, snapshot.find) : line

    if (snapshot && (!snapshot.find || snapshot.pending)) awaiting.set(line.id, snapshot)
    else awaiting.delete(line.id)

    return append(
      previous
        ? {
            ...rendered,
            deleted: previous.deleted ?? rendered.deleted,
            own: previous.own ?? line.own,
          }
        : rendered,
    )
  }

  function notice(event: ChatNotice) {
    if (rows.has(event.id) || retired.has(event.id) || eventTime(event.timestamp) === undefined)
      return

    return append({ ...event, system: true, senderId: '', senderName: '' })
  }

  function showModeration(event: Extract<Moderation, { kind: 'clear-sender' }>) {
    if (!event.notice) return

    const id = 'moderation:' + event.eventId
    const time = Date.parse(event.timestamp)

    if (!Number.isFinite(time) || seenModeration.has(id)) return

    seenModeration.add(id)
    if (seenModeration.size > replayLimit)
      seenModeration.delete(seenModeration.keys().next().value!)

    const { text, exact, name, login } = event.notice
    const noticeChatters = name
      ? [{ senderId: event.senderId, senderName: name, senderLogin: login, startsNotice: true }]
      : undefined

    // Both transports report the same action. Pair each delivery once and keep
    // the IRC wording, which includes the duration and distinguishes bans.
    for (const [otherId, other] of moderationNotices) {
      if (
        other.senderId !== event.senderId ||
        other.exact === exact ||
        Math.abs(other.time - time) > 2000
      )
        continue

      const line = rows.get(otherId)!

      if (exact)
        rows.set(otherId, { ...line, text, noticeChatters: noticeChatters ?? line.noticeChatters })
      moderationNotices.delete(otherId)
      return
    }
    notice({ id, text, timestamp: event.timestamp, noticeChatters })
    if (rows.has(id)) moderationNotices.set(id, { senderId: event.senderId, time, exact })
  }

  function resolveInitialSnapshot(snapshot: EmoteSnapshot, find: FindEmote, complete = true) {
    snapshot.find = find
    snapshot.pending = !complete

    for (const [id, waiting] of awaiting) {
      if (waiting !== snapshot) continue

      const row = rows.get(id)!
      const rendered = resolveMessageEmotes(row, find)

      if (rendered !== row) rows.set(id, rendered)
      if (complete && !provisional.has(id)) awaiting.delete(id)
    }
  }

  function moderate(event: Moderation) {
    if (event.kind === 'delete') {
      const line = rows.get(event.id)

      if (!line) retire(event.id)
      else if (!line.deleted) rows.set(event.id, { ...line, deleted: true })

      return false
    }

    const cutoff = clears.record(event)
    if (cutoff === undefined) {
      if (event.kind === 'clear-sender') showModeration(event)
      return false
    }

    const previousCount = rows.size
    for (const line of rows.values()) {
      if (event.kind === 'clear-sender' && line.senderId !== event.senderId) continue

      if (provisional.has(line.id)) {
        // Helix supplies no message time. An authoritative echo can establish it was sent after the clear.
        retire(line.id, line.deleted ? 'removed' : cutoff)
      } else if ((eventTime(line.timestamp) ?? 0n) <= cutoff) {
        if (event.kind === 'clear') retire(line.id)
        else {
          repeats.stopUsing(line)
          if (!line.deleted) rows.set(line.id, { ...line, deleted: true })
        }
      }
    }

    if (pending) {
      if (event.kind === 'clear' || pending.clearedSenders.size >= replayLimit) {
        pending.withholdReceipt = true
      } else {
        pending.clearedSenders.add(event.senderId)
      }
    }

    const rowsCleared = rows.size < previousCount
    if (event.kind === 'clear-sender') showModeration(event)
    return rowsCleared
  }

  function rememberSentArtwork(id: string, artwork: SentEmotes) {
    if (retired.get(id) === 'removed') return

    const row = rows.get(id)

    if (row && !provisional.has(id)) {
      if (row.senderId === artwork.viewerId)
        rows.set(
          id,
          resolveMessageEmotes(row, (name) => artwork.emotes.get(name), true),
        )
      return
    }

    sentArtwork.set(id, artwork)
    if (sentArtwork.size > replayLimit) sentArtwork.delete(sentArtwork.keys().next().value!)
  }

  function beginSend() {
    pending = { removed: new Set(), clearedSenders: new Set(), withholdReceipt: false }
  }

  function confirm(line: ChatLine, snapshot?: EmoteSnapshot) {
    line = withHighlight(line)
    const existing = rows.get(line.id)
    if (existing) {
      if (line.own && !existing.own && existing.senderId === line.senderId)
        rows.set(line.id, { ...existing, own: true })
      return
    }
    if (retired.has(line.id)) return

    if (pending?.removed.has(line.id)) {
      retire(line.id)
      return
    }

    if (pending?.withholdReceipt || pending?.clearedSenders.has(line.senderId)) {
      retire(line.id, clears.forSender(line.senderId))
      return
    }

    // Send receipts omit the color. Reuse this sender's latest authoritative value.
    const color = line.senderColor ?? senderColors.get(line.senderId)?.color
    if (color) line = { ...line, senderColor: color }

    const artwork = sentArtwork.get(line.id)
    provisional.add(line.id)

    if (artwork?.viewerId === line.senderId) {
      const fragments = line.fragments ?? [{ kind: 'text' as const, text: line.text }]
      const receipt = { ...line, fragments }
      line = resolveMessageEmotes(receipt, (name) => artwork.emotes.get(name))
    }

    if (snapshot) awaiting.set(line.id, snapshot)
    append(line)
  }

  function endSend() {
    pending = undefined
  }

  return {
    messages,
    holdReading,
    selectThread,
    threadMessages,
    awaitingEcho: (id: string) => awaitingDisplay.has(id) && provisional.has(id),
    setDisplaying,
    present,
    messageById: (id: string) => rows.get(id),
    localSlowMode,
    deliver,
    highlight,
    notice,
    freezeInitialArtwork() {
      for (const id of awaiting.keys()) {
        if (!provisional.has(id)) awaiting.delete(id)
      }
    },
    moderate,
    beginSend,
    rememberSentArtwork,
    confirm,
    endSend,
    resolveInitialSnapshot,
  }
}
