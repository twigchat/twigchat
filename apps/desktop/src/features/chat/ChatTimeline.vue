<template>
  <div class="timeline-region">
    <div
      ref="viewport"
      class="timeline"
      role="region"
      aria-label="Chat timeline"
      :aria-busy="preparingHistory"
      data-stable-hover
      tabindex="0"
      @scroll="onScroll"
      @wheel.passive="markScrollIntent"
      @pointerdown="markScrollIntent"
      @pointermove="dragScrollIntent"
      @touchmove.passive="markScrollIntent"
      @keydown="keyScrollIntent"
      @keydown.end.self.prevent="jumpToLatest"
    >
      <div class="timeline-contents">
        <ol
          ref="list"
          aria-label="Chat messages"
          :class="{ 'preparing-history': preparingHistory }"
          :inert="preparingHistory"
        >
          <ChatMessage
            v-for="line in messages"
            v-observe-size
            :key="line.id"
            v-memo="[line, canReply, appearance]"
            :appearance="appearance"
            :data-message-id="line.id"
            v-bind="chatMessageProps(line)"
            :kick="kick"
            :awaiting-echo="channel?.awaitingEcho(line.id)"
            interactive
            @profile="openProfile($event ?? line)"
            @mention="openMention"
            @present="channel?.present(line.id, !preparingHistory && $event)"
            :can-reply="canReply"
            @copy="emit('copy', $event)"
            @reply="emit('reply', line)"
          />
        </ol>
      </div>
    </div>
    <ChatterDialog
      v-if="selected"
      :key="selected.senderId || selected.senderLogin"
      :user="selected"
      @mention="openMention"
      :channel="channel"
      :viewer-id="viewerId"
      :kick="kick"
      @close="selected = undefined"
    />
    <UiIconButton
      v-if="scrolledBack"
      class="jump-to-latest"
      icon="down"
      variant="secondary"
      large
      label="Jump to latest"
      @click="jumpToLatest"
    />
  </div>
</template>

<script setup lang="ts">
import {
  computed,
  onBeforeUnmount,
  onBeforeUpdate,
  onMounted,
  onUpdated,
  shallowRef,
  useTemplateRef,
  type ObjectDirective,
} from 'vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import ChatterDialog from './ChatterDialog.vue'
import ChatMessage from './ChatMessage.vue'
import { useSavedChatSettings } from '../settings/chatSettings'
import { chatMessageProps } from './chatMessageProps'
import { useInitialChat } from './useInitialChat'
import type { Chatter, ChatLine, ChannelHistory, ReadingPosition } from './conversation'

const props = defineProps<{
  messages: readonly ChatLine[]
  readingPosition: ReadingPosition
  channel?: ChannelHistory
  viewerId?: string
  canReply: boolean
  kick?: boolean
}>()
const emit = defineEmits<{ copy: [text: string]; reply: [line: ChatLine] }>()
const selected = shallowRef<Chatter>()
function openProfile(user: Chatter) {
  selected.value = user
}
defineExpose({ openProfile, openMention, showLatest })
function openMention(login: string) {
  selected.value = props.messages.find(
    (line) => (line.senderLogin || line.senderName).toLowerCase() === login,
  ) ?? { senderLogin: login, senderName: login, senderId: '' }
}
const list = useTemplateRef('list')
const viewport = useTemplateRef('viewport')
const preparingHistory = computed(
  () => props.channel?.initialHistory === 'loading' || props.channel?.initialHistory === 'artwork',
)
useInitialChat(() => props.channel, viewport, list)
const appearance = useSavedChatSettings()
const scrolledBack = computed(() => !!props.readingPosition.anchor)
let lastScrollTop: number | undefined
let lastScrollHeight: number | undefined
let lastViewportWidth: number | undefined
let lastViewportHeight: number | undefined
let viewportLayoutChanged = false
let viewportLayoutFrame: number | undefined
let anchorRow: Element | undefined
let fractionalInset = 0
let scrollIntentUntil = 0

function markScrollIntent() {
  scrollIntentUntil = performance.now() + 200
}

function dragScrollIntent(event: PointerEvent) {
  if (event.buttons) markScrollIntent()
}

function keyScrollIntent(event: KeyboardEvent) {
  if (['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '].includes(event.key))
    markScrollIntent()
}

function onScroll() {
  if (viewport.value?.scrollTop === lastScrollTop) return

  if (readerNavigation()) {
    if (performance.now() <= scrollIntentUntil) markScrollIntent()
    capturePosition()
  } else restorePosition()
}

function captureReaderPosition() {
  if (readerNavigation()) capturePosition()
}

function markViewportLayoutChanged() {
  viewportLayoutChanged = true
  if (viewportLayoutFrame !== undefined) return

  viewportLayoutFrame = requestAnimationFrame(() => {
    viewportLayoutFrame = undefined
    if (viewportLayoutChanged) restorePosition()
  })
}

const viewportObserver =
  typeof MutationObserver === 'undefined'
    ? undefined
    : new MutationObserver(markViewportLayoutChanged)

function readerNavigation() {
  const view = viewport.value
  if (!view || view.scrollTop === lastScrollTop) return false
  if (performance.now() <= scrollIntentUntil) return true

  // Find, focus and other browser navigation can scroll without a DOM key event.
  // Accept that movement when neither content size nor viewport layout changed.
  return (
    !viewportLayoutChanged &&
    !viewportObserver?.takeRecords().length &&
    view.clientWidth === lastViewportWidth &&
    view.clientHeight === lastViewportHeight &&
    view.scrollHeight === lastScrollHeight
  )
}

function rememberScroll(view: HTMLElement) {
  lastScrollTop = view.scrollTop
  lastScrollHeight = view.scrollHeight
  lastViewportWidth = view.clientWidth
  lastViewportHeight = view.clientHeight
  viewportObserver?.takeRecords()
  viewportLayoutChanged = false
}

function setFractionalInset(view: HTMLElement, inset: number) {
  if (fractionalInset === inset) return

  fractionalInset = inset
  view.style.setProperty('--reading-inset', inset + 'px')
}
// Before Vue patches the rows, their reading position still belongs to the previous conversation.
let displayedPosition = props.readingPosition
let displayedChannel = props.channel
// Image decoding and text fallback can resize a row between Vue updates.
const resizeObserver =
  typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(restorePosition)
const vObserveSize: ObjectDirective<HTMLElement> = {
  mounted(row) {
    resizeObserver?.observe(row, { box: 'border-box' })
  },
  unmounted(row) {
    resizeObserver?.unobserve(row)
  },
}

function atBottom(view: HTMLElement) {
  return view.scrollHeight - view.clientHeight - view.scrollTop <= 1
}

function capturePosition() {
  const view = viewport.value
  const rows = list.value?.children

  if (!view?.isConnected || !view.clientHeight || !rows) return
  // A row can reflow before the resize observer runs. Keep the saved anchor
  // across intervening chat updates until the viewport actually scrolls.
  if (view.scrollTop === lastScrollTop) return

  if (atBottom(view)) {
    // Native anchoring can reach the live edge when artwork shrinks. Keep the
    // reading position so it can be restored when the chat grows again.
    const height = view.scrollHeight
    const shrank = lastScrollHeight !== undefined && height < lastScrollHeight

    if (lastScrollTop === undefined || (!shrank && height > view.clientHeight)) {
      displayedPosition.anchor = undefined
      displayedChannel?.holdReading()
    }
    rememberScroll(view)
    return
  }

  rememberScroll(view)
  const top = view.getBoundingClientRect().top
  let first = 0
  let end = rows.length

  while (first < end) {
    const middle = Math.floor((first + end) / 2)

    if (rows[middle].getBoundingClientRect().bottom <= top) first = middle + 1
    else end = middle
  }

  const row = rows[first]
  const id = row?.getAttribute('data-message-id')

  if (id) {
    anchorRow = row
    displayedPosition.anchor = { id, offset: row.getBoundingClientRect().top - top }
    displayedChannel?.holdReading(id)
  }
}

function restorePosition() {
  if (displayedChannel !== props.channel) {
    displayedChannel?.holdReading()
    displayedChannel = props.channel
  }
  displayedPosition = props.readingPosition
  const view = viewport.value
  const rows = list.value
  const position = displayedPosition.anchor

  if (!view?.isConnected || !view.clientHeight || !rows) return

  const rowsCleared = displayedPosition.rowsCleared
  displayedPosition.rowsCleared = false

  if (!position) {
    displayedChannel?.holdReading()
    anchorRow = undefined
    setFractionalInset(view, 0)
    if (!atBottom(view)) view.scrollTop = view.scrollHeight
    if (view.scrollHeight > view.clientHeight) {
      // The integer scroll limit leaves a changing fraction as old rows retire.
      // Align the actual content edge, including while following live chat.
      const gap = rows.getBoundingClientRect().bottom - view.getBoundingClientRect().bottom
      setFractionalInset(view, gap)
    }
    rememberScroll(view)
    return
  }

  if (
    anchorRow?.parentElement !== rows ||
    anchorRow.getAttribute('data-message-id') !== position.id
  ) {
    anchorRow = Array.from(rows.children).find(
      (child) => child.getAttribute('data-message-id') === position.id,
    )
  }

  if (!anchorRow) {
    // The anchor can still be preparing its first badge or photo after a room switch.
    if (props.messages.some((line) => line.id === position.id)) return

    setFractionalInset(view, 0)
    view.scrollTop = 0
    lastScrollTop = undefined
    capturePosition()
    return
  }

  displayedChannel?.holdReading(position.id)
  const bounds = anchorRow.getBoundingClientRect()
  if (!bounds.height) return
  const offset = bounds.top - view.getBoundingClientRect().top
  // If a more compact layout removed the part being read, show the start of that message.
  const savedOffset = bounds.height > 0 && -position.offset >= bounds.height ? 0 : position.offset

  if (savedOffset !== position.offset)
    displayedPosition.anchor = { id: position.id, offset: savedOffset }
  // Rows have fractional heights, while scrollTop can round to a whole pixel.
  // Keep the remaining correction out of layout and the scrollable height.
  if (offset !== savedOffset) {
    const scrollTop = view.scrollTop
    const target = scrollTop + offset - savedOffset + fractionalInset

    // Even a write that rounds back to the same pixel interrupts a scroll in progress.
    if (Math.abs(target - scrollTop) > 0.5) view.scrollTop = target

    const remainder = target - view.scrollTop
    setFractionalInset(view, Math.abs(remainder) <= 1 ? remainder : 0)
  }
  rememberScroll(view)

  // A moderation clear can remove the rest of the conversation below the reader.
  if (rowsCleared && atBottom(view)) displayedPosition.anchor = undefined
}

function showLatest() {
  scrollIntentUntil = 0
  displayedPosition.anchor = undefined
  restorePosition()
}

function jumpToLatest() {
  showLatest()
  viewport.value?.focus({ preventScroll: true })
}

onBeforeUpdate(captureReaderPosition)
onBeforeUnmount(() => {
  captureReaderPosition()
  displayedChannel?.holdReading()
  resizeObserver?.disconnect()
  viewportObserver?.disconnect()
  window.removeEventListener('resize', markViewportLayoutChanged)
  if (viewportLayoutFrame !== undefined) cancelAnimationFrame(viewportLayoutFrame)
})
onUpdated(restorePosition)
onMounted(() => {
  if (viewport.value) {
    resizeObserver?.observe(viewport.value)
    viewportObserver?.observe(viewport.value, {
      attributes: true,
      attributeFilter: ['style', 'class'],
    })
  }
  window.addEventListener('resize', markViewportLayoutChanged)

  restorePosition()
})
</script>

<style scoped src="./timeline.css"></style>

<style scoped>
.timeline-region {
  position: relative;
  display: grid;
  grid-template-rows: minmax(0, 1fr);
  min-height: 0;
}

.preparing-history {
  visibility: hidden;
}

.jump-to-latest {
  position: absolute;
  inset-block-end: var(--space-2);
  inset-inline-start: 50%;
  transform: translateX(-50%);
  border-radius: 50%;
}
</style>
