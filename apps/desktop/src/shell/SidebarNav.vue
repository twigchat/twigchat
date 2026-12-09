<template>
  <nav class="rail" aria-label="Workspace" @focusin="rememberFocusBeforeRail">
    <div class="rail-group">
      <button
        type="button"
        class="rail-item"
        aria-label="Open Home"
        data-tooltip="Home"
        :aria-current="page === 'home' ? 'page' : undefined"
        @click="emit('home')"
      >
        <span class="round-action"><UiIcon name="home" /></span>
      </button>
    </div>

    <div class="chats" role="group" aria-label="Chats">
      <div
        class="channels"
        :data-tooltip-suspended="menu ? '' : undefined"
        :aria-label="preview ? 'Channel previews' : 'Joined channels'"
      >
        <div
          v-for="entry in chatEntries"
          :key="entry.key"
          class="rail-slot"
          :draggable="!preview"
          :class="{
            'drop-before': drop?.key === entry.key && !drop.after,
            'drop-after': drop?.key === entry.key && drop.after,
          }"
          @dragstart="startDrag($event, entry.key)"
          @dragover="overChannel($event, entry.key)"
          @drop="dropChannel($event, entry.key)"
          @dragend="endDrag"
        >
          <button
            v-if="!('peer' in entry)"
            class="rail-item"
            type="button"
            :aria-label="`Open ${entry.channel.login} ${entry.channel.platform === 'kick' ? 'Kick ' : ''}${preview ? 'preview' : 'chat'}`"
            :data-tooltip="entry.title"
            :data-tooltip-image="entry.thumbnail"
            :data-tooltip-started-at="entry.startedAt"
            :aria-description="entry.description"
            aria-haspopup="menu"
            :aria-expanded="menu?.entry.key === entry.key"
            :aria-current="entry.active ? 'page' : undefined"
            @click="$event.detail < 2 && openChannel(entry.channel)"
            @dblclick="emit('play', entry.channel)"
            @pointerdown.right="rememberPointerFocus"
            @contextmenu.prevent="openMenu(entry, $event)"
            @keydown.shift.f10.prevent="openMenu(entry, $event)"
            @keydown.context-menu.prevent="openMenu(entry, $event)"
          >
            <UiAvatar v-bind="entry.avatar" lazy />
            <UiChannelBadges
              :status="entry.live ? 'Live' : undefined"
              :count="entry.count"
              overlay
              aria-hidden="true"
            />
            <span v-if="entry.unread" class="unread" aria-hidden="true"></span>
          </button>
          <button
            v-else
            type="button"
            class="rail-item"
            :aria-label="`Open whisper from @${entry.peer.login}`"
            :data-tooltip="`@${entry.peer.login}\nWhisper`"
            aria-haspopup="menu"
            :aria-expanded="menu?.entry.key === entry.key"
            :aria-current="activeWhisper === entry.peer.id ? 'page' : undefined"
            @click="openWhisper(entry.peer.id)"
            @pointerdown.right="rememberPointerFocus"
            @contextmenu.prevent="openMenu(entry, $event)"
            @keydown.shift.f10.prevent="openMenu(entry, $event)"
            @keydown.context-menu.prevent="openMenu(entry, $event)"
          >
            <TwitchAvatar :user-id="entry.peer.id" :name="entry.peer.name" />
            <span v-if="entry.peer.unread" class="unread" aria-label="Unread whisper"></span>
          </button>
        </div>
        <button
          ref="searchButton"
          type="button"
          class="rail-item search-chats"
          aria-label="Search chats"
          data-tooltip="Search chats"
          aria-haspopup="dialog"
          :aria-expanded="!!searchOpen"
          draggable="false"
          @click="toggleSearch"
        >
          <span class="round-action"><UiIcon name="plus" /></span>
        </button>
      </div>
    </div>

    <SidebarChannelMenu
      v-if="menu && menuProps"
      :key="menu.id"
      :menu="menuProps"
      :over-player="!!playingChannelKey"
      @action="onMenuAction"
    />

    <button
      type="button"
      class="rail-item account"
      aria-label="Open Account"
      data-tooltip="Account"
      :aria-current="page === 'account' ? 'page' : undefined"
      @click="emit('account')"
    >
      <span class="round-action"><UiIcon name="account" /></span>
    </button>
  </nav>
</template>

<script setup lang="ts">
import { computed, nextTick, reactive, shallowRef, useTemplateRef, watch } from 'vue'
import type { ChannelPreference, JoinedChannel } from '../features/home/useJoinedChannels'
import { compactAudience, streamLabels } from '../features/home/streamLabels'
import type { StreamDetails } from '../features/home/channelStream'
import { previewChannels, previewKey, type PreviewChannel } from '../features/preview/channels'
import UiAvatar from '../ui/UiAvatar.vue'
import UiChannelBadges from '../ui/UiChannelBadges.vue'
import UiIcon from '../ui/UiIcon.vue'
import SidebarChannelMenu from './SidebarChannelMenu.vue'
import type { ChannelMenuAction, ChannelMenuProps } from './channelMenu'
import { useSidebarOrder } from './useSidebarOrder'
import TwitchAvatar from '../features/account/TwitchAvatar.vue'
import type { WhisperThread } from '../features/whispers/useWhispers'
import { playerChannelKey } from '../features/streams/streamSource'

type SidebarChannel = JoinedChannel | PreviewChannel

const props = defineProps<{
  page: string
  accountLogin?: string
  joinedChannels?: JoinedChannel[]
  unreadMemberships?: ReadonlySet<string>
  streams?: ReadonlyMap<string, StreamDetails>
  activeMembershipId?: string
  whispers?: WhisperThread[]
  activeWhisper?: string
  preview: boolean
  searchOpen?: boolean
  playingChannelKey?: string
}>()
const emit = defineEmits<{
  home: []
  account: []
  search: []
  whisper: [id: string]
  'leave-whisper': [id: string]
  'open-joined': [channel: JoinedChannel]
  leave: [channel: JoinedChannel]
  move: [membershipId: string, target: string, after: boolean]
  play: [channel: SidebarChannel, url?: string]
  stop: []
  'manage-links': [channel: JoinedChannel]
  'channel-preference': [channel: JoinedChannel, preference: ChannelPreference, enabled: boolean]
  channel: [channel: PreviewChannel]
}>()

const hiddenChannels = reactive(new Set<string>())
const previewUnread = reactive(new Set(['snailpace']))
const searchButton = useTemplateRef('searchButton')

defineExpose({ focusSearchButton: () => searchButton.value?.focus() })

type ChannelEntry = ReturnType<typeof joinedEntry> | ReturnType<typeof previewEntry>
type MenuEntry = ChannelEntry | { key: string; peer: WhisperThread }

const channels = computed<ChannelEntry[]>(() => {
  if (props.preview) {
    return previewChannels
      .filter((channel) => !hiddenChannels.has(previewKey(channel)))
      .map(previewEntry)
  }

  return (props.joinedChannels ?? []).map(joinedEntry)
})
const { chatEntries, drop, startDrag, overChannel, dropChannel, endDrag } = useSidebarOrder(
  channels,
  () => props.whispers,
  () => props.accountLogin,
  (membership, target, after) => emit('move', membership, target, after),
)

let nextMenuId = 0
const menu = shallowRef<{
  id: number
  entry: MenuEntry
  x: number
  y: number
  opener: HTMLElement
  focusBeforeMenu: HTMLElement | null
} | null>(null)
let previousFocus: WeakRef<HTMLElement> | undefined
const menuMembership = computed(() => {
  const entry = menu.value?.entry

  if (!entry || !('channel' in entry) || !('membershipId' in entry.channel)) return

  const { membershipId } = entry.channel
  return props.joinedChannels?.find((channel) => channel.membershipId === membershipId)
})

const menuProps = computed<ChannelMenuProps | undefined>(() => {
  if (!menu.value) return

  const { entry, x, y } = menu.value
  const key = 'channel' in entry ? playerChannelKey(entry.channel) : undefined
  const membership = menuMembership.value
  return {
    login: 'peer' in entry ? entry.peer.login : entry.channel.login,
    whisper: 'peer' in entry,
    preview: props.preview,
    playing: key !== undefined && props.playingChannelKey === key,
    x,
    y,
    unread: key !== undefined && !membership && previewUnread.has(key),
    localSlowMode: !!membership?.localSlowMode,
    keepConnection: !!membership?.keepConnection,
    mentionSoundsMuted: !!membership?.mentionSoundsMuted,
    goLiveMuted: !!membership?.goLiveMuted,
    categoryChangeNotifications: !!membership?.categoryChangeNotifications,
    streamLinks: membership?.streamLinks,
  }
})

function onMenuAction(action: ChannelMenuAction) {
  switch (action.type) {
    case 'play':
      return playStream(action.url)
    case 'stop':
      return stopStream()
    case 'leave':
      return leaveChat()
    case 'mark':
      return toggleUnread()
    case 'manageLinks':
      return manageStreamLinks()
    case 'togglePreference':
      return togglePreference(action.preference)
    case 'close':
      return closeMenu(action.restoreFocus)
  }
}
watch([() => props.page, () => props.activeMembershipId, () => props.activeWhisper], ([page]) => {
  hiddenChannels.delete(page)
  previewUnread.delete(page)
  menu.value = null
  previousFocus = undefined
})
watch(
  () => props.whispers,
  (whispers) => {
    const entry = menu.value?.entry
    if (entry && 'peer' in entry && !whispers?.includes(entry.peer)) closeMenu(false)
  },
)

function joinedEntry(channel: JoinedChannel) {
  const isUnread = props.unreadMemberships?.has(channel.membershipId)
  const name = channel.displayName || channel.login
  const kick = channel.platform === 'kick'
  const stream = props.streams?.get(kick ? `kick:${channel.id}` : channel.id)
  const labels = streamLabels(name, stream)
  const description = [labels.description, isUnread && 'Unread messages.']
    .filter(Boolean)
    .join('. ')

  return {
    key: channel.membershipId,
    channel,
    title: labels.tooltip,
    thumbnail: stream?.thumbnail,
    startedAt: stream?.live ? stream.startedAt : undefined,
    active: props.page === 'live' && props.activeMembershipId === channel.membershipId,
    avatar: { name, src: channel.avatarUrl },
    description: description || undefined,
    unread: isUnread,
    live: stream?.live === true,
    count: labels.compactCount,
  } as const
}

function previewEntry(channel: PreviewChannel) {
  const key = previewKey(channel)
  const isUnread = previewUnread.has(key)
  const description = channel.live ? 'Sample live channel.' : 'Sample channel.'

  return {
    key,
    channel,
    title: [channel.login, channel.category].filter(Boolean).join('\n'),
    thumbnail: undefined,
    startedAt: undefined,
    active: props.page === key,
    avatar: { name: channel.login, artwork: channel.artwork },
    description: isUnread ? `${description} Unread messages.` : description,
    live: channel.live,
    unread: isUnread,
    count: compactAudience.format(channel.audience).toLowerCase(),
  } as const
}

function rememberFocusBeforeRail(event: FocusEvent) {
  const previous = event.relatedTarget
  const rail = event.currentTarget

  if (rail instanceof HTMLElement && previous instanceof HTMLElement && !rail.contains(previous)) {
    previousFocus = new WeakRef(previous)
  }
}

function rememberPointerFocus(event: PointerEvent) {
  const focused = document.activeElement

  if (
    focused instanceof HTMLElement &&
    focused !== document.body &&
    focused !== event.currentTarget
  ) {
    previousFocus = new WeakRef(focused)
  }
}

function openMenu(entry: MenuEntry, event: MouseEvent | KeyboardEvent) {
  const opener = event.currentTarget

  if (!(opener instanceof HTMLElement)) {
    return
  }

  const bounds = opener.getBoundingClientRect()
  const x = event instanceof MouseEvent ? event.clientX : bounds.right
  const y = event instanceof MouseEvent ? event.clientY : bounds.top
  const focused = document.activeElement
  const focusBeforeMenu =
    focused instanceof HTMLElement && focused !== opener && focused !== document.body
      ? focused
      : (previousFocus?.deref() ?? null)

  menu.value = { id: ++nextMenuId, entry, x, y, opener, focusBeforeMenu }
}

function closeMenu(restoreFocus: boolean) {
  const opener = menu.value?.opener

  menu.value = null

  if (restoreFocus) {
    nextTick(() => opener?.focus())
  }
}

function toggleSearch() {
  closeMenu(false)
  emit('search')
}

function openChannel(channel: SidebarChannel) {
  closeMenu(true)

  if ('id' in channel) {
    emit('open-joined', channel)

    return
  }

  previewUnread.delete(previewKey(channel))
  emit('channel', channel)
}

function openWhisper(id: string) {
  closeMenu(false)
  emit('whisper', id)
}

function toggleUnread() {
  const entry = menu.value?.entry
  if (!entry || !('channel' in entry)) return

  const key = playerChannelKey(entry.channel)

  if (previewUnread.has(key)) {
    previewUnread.delete(key)
  } else {
    previewUnread.add(key)
  }

  closeMenu(true)
}

function togglePreference(preference: ChannelPreference) {
  const channel = menuMembership.value

  if (channel) emit('channel-preference', channel, preference, !channel[preference])
  closeMenu(true)
}

function playStream(url?: string) {
  const entry = menu.value?.entry
  if (entry && 'channel' in entry) emit('play', entry.channel, url)
  closeMenu(true)
}

function stopStream() {
  emit('stop')
  closeMenu(true)
}

function manageStreamLinks() {
  if (menuMembership.value) emit('manage-links', menuMembership.value)
  closeMenu(false)
}

function leaveChat() {
  if (!menu.value) return

  const { entry, opener, focusBeforeMenu } = menu.value

  if ('channel' in entry && !('id' in entry.channel)) {
    const key = previewKey(entry.channel)
    const home = opener.closest('nav')?.querySelector<HTMLButtonElement>('button')

    hiddenChannels.add(key)
    if (props.playingChannelKey === playerChannelKey(entry.channel)) emit('stop')
    closeMenu(false)
    if (props.page === key) emit('home')

    nextTick(() => home?.focus())
    return
  }

  const activeEntry = opener.closest('nav')?.querySelector<HTMLElement>('[aria-current="page"]')
  const returnTo =
    focusBeforeMenu?.isConnected && !focusBeforeMenu.closest('[inert]')
      ? focusBeforeMenu
      : activeEntry

  closeMenu(false)
  returnTo?.focus({ preventScroll: true })
  if ('peer' in entry) emit('leave-whisper', entry.peer.id)
  else if ('id' in entry.channel) emit('leave', entry.channel)
}
</script>

<style scoped>
.rail {
  display: flex;
  flex-direction: column;
  width: var(--rail-width);
  min-height: 0;
  padding-block: var(--space-2);
  background: var(--color-sidebar-surface);
  border-right: 1px solid var(--color-sidebar-divider);
}

.rail-group {
  display: grid;
  justify-items: center;
  align-content: start;
  gap: var(--space-1);
}

.chats {
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.channels {
  --rail-content-width: calc(var(--rail-width) - 1px);
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  overflow-x: hidden;
  overflow-y: auto;
  scrollbar-width: thin;
  scrollbar-gutter: stable;
  padding-block-end: var(--space-1);
}

/* Center artwork against the rail, including the space reserved for the scrollbar. */
.channels .rail-item {
  grid-template-columns: var(--rail-content-width);
  overflow: clip;
}

.chats::before,
.account::before {
  content: '';
  display: block;
  width: 2rem;
  height: 1px;
  margin: var(--space-2) auto;
  background: var(--color-sidebar-divider);
}

.chats::before,
.account {
  flex: none;
}

.search-chats {
  flex: none;
}

.rail-item {
  position: relative;
  display: grid;
  place-items: center;
  width: 100%;
  padding: var(--space-1) 0;
  border: 0;
  background: transparent;
  color: var(--color-sidebar-action-text);
  text-decoration: none;
  cursor: pointer;
}

.rail-item[aria-current]::after {
  content: '';
  position: absolute;
  inset: 20% auto 20% 0;
  width: 3px;
  border-radius: var(--radius-control);
  background: var(--color-accent);
}

.round-action {
  display: grid;
  place-items: center;
  width: var(--rail-action-size);
  aspect-ratio: 1;
  border-radius: 50%;
  background: var(--color-accent);
  font-size: 1.35rem;
}

.rail-item:hover .round-action {
  background: var(--color-accent-hover);
}
.drop-before {
  box-shadow: inset 0 2px var(--color-accent);
}
.rail-slot {
  flex: none;
  width: 100%;
}
.drop-after {
  box-shadow: inset 0 -2px var(--color-accent);
}
.account {
  margin-block-start: auto;
}

.unread {
  position: absolute;
  top: var(--space-1);
  border: 2px solid var(--color-sidebar-surface);
  right: calc(50% - var(--rail-action-size) / 2);
  width: 0.75rem;
  height: 0.75rem;
  border-radius: 50%;
  background: var(--color-channel-unread);
}
.account[aria-current]::after {
  inset-block-start: 42%;
}
.rail-item :deep(.avatar.initial) {
  background: var(--color-accent);
  color: var(--color-sidebar-action-text);
}
</style>
