<template>
  <WindowTitleBar />
  <UiTooltip />
  <div
    class="workspace"
    :data-view="workspaceView"
    :class="{
      watching: streamSource,
      stacked: streamSource && !sideBySide,
      'watching-twitch': streamSource?.kind === 'twitch',
    }"
    :style="streamSource && { '--standalone-width': standaloneWidth + 'px' }"
  >
    <SidebarNav
      ref="sidebar"
      :page="page === 'chat' ? previewKey(channel) : page"
      :account-login="accountLogin"
      :joined-channels="channels"
      :whispers="Array.from(whispers.threads.values())"
      :active-whisper="page === 'whisper' ? whisper?.id : undefined"
      @whisper="showWhisper"
      @leave-whisper="leaveWhisper"
      :streams="streams"
      :playing-channel-key="streamSource?.channelKey"
      :unread-memberships="unreadMemberships"
      :active-membership-id="selection?.channel?.membershipId"
      :preview="!desktop"
      :search-open="searchOpen"
      @search="searchOpen = !searchOpen"
      @home="navigate('home')"
      @account="navigate('account')"
      @channel="openChannel"
      @open-joined="showChat"
      @leave="leave"
      @move="moveChannel"
      @channel-preference="setChannelPreference"
      @play="play"
      @stop="closePlayer"
      @manage-links="editing = $event.membershipId"
    />
    <StreamPane
      :source="streamSource"
      :viewer-id="browserViewerId"
      :kick-viewer-id="kickStatus && (kickStatus.selected?.id ?? null)"
    />
    <DialogRegion ref="dialogs">
      <HomeView v-if="page === 'home'" />
      <AccountView
        v-else-if="page === 'account'"
        :account="account"
        :kick-viewer="kickStatus?.selected"
        :channels="twitchChannels"
        @twitch-accounts="openTwitchAccount"
        @kick-accounts="openKickAccount"
      />
      <KeepAlive>
        <ChatPreview v-if="page === 'chat'" :channel="channel" />
      </KeepAlive>
      <LiveChat
        v-if="page === 'live' && selection"
        ref="liveChat"
        :key="selection.conversation.key"
        :conversation="selection.conversation"
        :access="selection.access"
        :resolve-recipient="whispers.resolve"
        @whisper="showWhisper"
        @account="openTwitchAccount"
      />
      <WhisperChat
        v-if="page === 'whisper' && whisper"
        ref="whisperChat"
        :key="whisper.id"
        v-model="whisper.draft"
        :thread="whisper"
        :viewer-id="signedInViewer?.id"
        @send="whispers.send(whisper)"
      />
      <AppDialog
        v-if="searchOpen"
        title="Search chats"
        layout="fixed"
        :inactive="
          twitchAccountsOpen ||
          kickAccountsOpen ||
          !!whisperError ||
          !!workspaceError ||
          !!editingChannel
        "
        @close="searchOpen = false"
      >
        <ChannelSearch
          ref="search"
          :desktop="desktop"
          :viewer-id="signedInViewer?.id"
          :kick-directory-key="kickDirectoryKey"
          :guest-available="guestAvailable"
          :joined-channels="channels"
          :streams="streams"
          :playing-channel-key="streamSource?.channelKey"
          @search-results="showSearchResults"
          @channel="openChannel"
          @join="joinChannel"
          @join-kick="openKickLogin"
          @watch-kick="watchKickFromSearch"
          @close-stream="closeStreamFromSearch"
          @open-joined="showChat"
          @open-result="openSearchResult"
          @account="openTwitchAccount"
        />
      </AppDialog>
      <AppDialog v-if="whisperError" title="Twitch whispers" @close="whisperError = ''">
        <p role="alert">{{ whisperError }}</p>
        <UiButton @click="whispers.listen">Try again</UiButton>
      </AppDialog>
      <AppDialog v-if="twitchAccountsOpen" title="Twitch accounts" @close="closeTwitchAccount">
        <TwitchAccountPanel :account="account" />
      </AppDialog>
      <AppDialog v-if="kickAccountsOpen" title="Kick accounts" @close="closeKickAccount">
        <KickAccountPanel :account="kickAccount" />
      </AppDialog>
      <AppDialog v-if="workspaceError" title="Joined channels" @close="workspaceError = ''">
        <p role="alert">{{ workspaceError }}</p>
      </AppDialog>
      <StreamLinksDialog
        v-if="editingChannel"
        :key="editingChannel.membershipId"
        :channel="editingChannel"
        @close="editing = undefined"
        @saved="refresh"
      />
    </DialogRegion>
  </div>
</template>

<script setup lang="ts">
import { isTauri } from '@tauri-apps/api/core'
import { computed, nextTick, onMounted, provide, ref, useTemplateRef, watch } from 'vue'
import AccountView from './features/account/AccountView.vue'
import TwitchAccountPanel from './features/account/TwitchAccountPanel.vue'
import KickAccountPanel from './features/account/KickAccountPanel.vue'
import { useKickAccount } from './features/account/useKickAccount'
import { emptyFilters, messageVisibility } from './features/chat/messageVisibility'
import { useTwitchAccount } from './features/account/useTwitchAccount'
import {
  kickProfileAvatarsKey,
  profileAvatarsKey,
  useProfileAvatars,
} from './features/account/profileAvatars'
import { useFocusedChatTime } from './features/account/useFocusedChatTime'
import ChatPreview from './features/chat/ChatPreview.vue'
import LiveChat from './features/chat/LiveChat.vue'
import { chatBadgeLookup, useChatBadges } from './features/chat/chatBadges'
import { createNotepad, notepadKey } from './features/chat/notepad'
import { chatSettingsKey, createChatSettings } from './features/settings/chatSettings'
import { userScriptsKey, createUserScripts } from './features/settings/userScripts'
import { chatFiltersKey, createChatFilters } from './features/settings/chatFilters'
import type { EmoteCounts } from './features/chat/emoteUsage'
import { useViewerEmotes } from './features/chat/useViewerEmotes'
import { usePersonalSevenTv } from './features/chat/usePersonalSevenTv'
import HomeView from './features/home/HomeView.vue'
import ChannelSearch from './features/home/ChannelSearch.vue'
import { useChannelSelection } from './features/home/useChannelSelection'
import {
  isTwitchChannel,
  useJoinedChannels,
  type ChannelProfile,
  type JoinedChannel,
} from './features/home/useJoinedChannels'
import { useChannelStreams } from './features/home/useChannelStreams'
import { previewChannels, previewKey, type PreviewChannel } from './features/preview/channels'
import SidebarNav from './shell/SidebarNav.vue'
import UiTooltip from './ui/UiTooltip.vue'
import WindowTitleBar from './shell/WindowTitleBar.vue'
import AppDialog from './ui/AppDialog.vue'
import StreamPane from './features/streams/StreamPane.vue'
import StreamLinksDialog from './features/streams/StreamLinksDialog.vue'
import { useChannelPlayer } from './features/streams/useChannelPlayer'
import DialogRegion from './ui/DialogRegion.vue'
import UiButton from './ui/UiButton.vue'
import WhisperChat from './features/whispers/WhisperChat.vue'
import { useWhispers, whisperActionsKey } from './features/whispers/useWhispers'

const props = defineProps<{ savedEmoteCounts?: EmoteCounts }>()
const account = useTwitchAccount()
const desktop = isTauri()
const kickAccount = useKickAccount(desktop)
const { status: kickStatus, access: kickAccess, directoryKey: kickDirectoryKey } = kickAccount
provide(userScriptsKey, createUserScripts(desktop))
const notepad = createNotepad(desktop)
provide(notepadKey, notepad)
const chatSettings = createChatSettings(desktop)
const chatSettingsLoaded = chatSettings.load()
provide(chatSettingsKey, chatSettings)
const viewer = computed(() => {
  const state = account.screen.value

  return 'viewer' in state ? state.viewer : undefined
})
const filters = createChatFilters(desktop, () => viewer.value)
const kickVisible = computed(() =>
  messageVisibility(filters.saved.value ?? emptyFilters, kickStatus.value?.selected, true),
)
provide(chatFiltersKey, filters)
const {
  channels,
  error: workspaceError,
  refresh,
  leave,
  updateProfile,
  setChannelPreference,
  moveChannel,
} = useJoinedChannels()
const twitchChannels = computed(() => channels.value.filter(isTwitchChannel))
const {
  source: streamSource,
  standaloneWidth,
  sideBySide,
  play,
  close: closePlayer,
  editing,
  editingChannel,
} = useChannelPlayer(channels, desktop)
const signedInViewer = computed(() =>
  account.screen.value.kind === 'signed-in' ? account.screen.value.viewer : undefined,
)
const {
  streams: twitchStreams,
  showSearchResults,
  receiveStreamEvent,
} = useChannelStreams(
  () => account.browserViewerId.value ?? undefined,
  () => twitchChannels.value,
)
const kickChannels = computed(() => channels.value.filter((channel) => channel.platform === 'kick'))
const { streams: kickStreams } = useChannelStreams(
  () => kickDirectoryKey.value,
  () => kickChannels.value,
  'kick',
)
const streams = computed(() => {
  const all = new Map(twitchStreams.value)
  for (const [id, details] of kickStreams.value) all.set(`kick:${id}`, details)
  return all
})
const {
  current: selection,
  unreadMemberships,
  open,
  blur,
  syncJoinedChannels,
  replaceReaders,
} = useChannelSelection(
  refresh,
  updateProfile,
  props.savedEmoteCounts,
  (message) => filters.visible.value(message),
  (channel, event) => {
    if (isTwitchChannel(channel)) receiveStreamEvent(channel, event)
  },
  (message) => kickVisible.value(message),
  () =>
    chatSettings.saved.value?.loadRecentChatHistory ??
    chatSettingsLoaded.then(() => chatSettings.saved.value?.loadRecentChatHistory === true),
)
const sidebar = useTemplateRef('sidebar')
const search = useTemplateRef('search')
const searchOpen = ref(false)
const liveChat = useTemplateRef('liveChat')
const { guestAvailable, access, browserViewerId } = account
provide(profileAvatarsKey, useProfileAvatars(access, twitchChannels))
provide(kickProfileAvatarsKey, useProfileAvatars(kickAccess, kickChannels))
const accountLogin = computed(() => viewer.value?.login)
type Page = 'home' | 'account' | 'chat' | 'live' | 'whisper'
const page = ref<Page>('home')
const workspaceView = computed(() =>
  page.value === 'home' || page.value === 'account' ? 'standard' : 'conversation',
)
const whispers = useWhispers(
  () => (viewer.value?.canWhisper && access.value.kind === 'viewer' ? access.value : undefined),
  () => page.value === 'whisper',
)
provide(whisperActionsKey, { resolve: whispers.resolve, open: showWhisper })
const { current: whisper, listenerError: whisperError } = whispers
const whisperChat = useTemplateRef('whisperChat')
watch(whisper, (thread) => {
  if (!thread && page.value === 'whisper') navigate('home')
})

async function showWhisper(id: string) {
  whispers.open(id)
  if (whisper.value?.id !== id) return

  navigate('whisper')
  await nextTick()
  if (whisper.value?.id === id) whisperChat.value?.focusDraft()
}

async function leaveWhisper(id: string) {
  const active = page.value === 'whisper' && whisper.value?.id === id
  whispers.leave(id)
  if (!active) return

  await nextTick()
  if (page.value === 'home') sidebar.value?.focusSearchButton()
}
const twitchAccountsOpen = ref(false)
const kickAccountsOpen = ref(false)
let kickAccessOnOpen = kickAccess.value
let kickViewerOnOpen = kickAccount.status.value?.selected?.id
let accountOrigin: Page = 'home'
let accountOriginChannel: JoinedChannel | undefined
let accessOnOpen = access.value
const channel = ref(previewChannels[0])
const visibleChat = computed(() =>
  page.value === 'live' ? selection.value?.conversation : undefined,
)
const dialogs = useTemplateRef('dialogs')
if (desktop) {
  useFocusedChatTime(() =>
    page.value === 'live' && dialogs.value?.openDialogs === 0
      ? selection.value?.channel
      : undefined,
  )
}

provide(
  chatBadgeLookup,
  useChatBadges(access, () => activeTwitch()?.channel?.id, twitchChannels),
)

useViewerEmotes(account.emoteGrant, activeTwitch, twitchChannels)

usePersonalSevenTv(access, activeTwitch)
usePersonalSevenTv(kickAccess, () =>
  page.value === 'live' && selection.value?.access.platform === 'kick'
    ? selection.value
    : undefined,
)

function activeTwitch() {
  return page.value === 'live' && selection.value?.access.platform !== 'kick'
    ? selection.value
    : undefined
}

watch(
  [visibleChat, () => !!visibleChat.value?.readingPosition.anchor],
  ([chat, scrolledBack], [previous]) => {
    if (previous && chat !== previous) {
      previous.setView('away')
      chat?.markRead()
    }

    chat?.setView(scrolledBack ? 'history' : 'latest')
  },
  { flush: 'sync' },
)

onMounted(() => {
  void notepad.load()
  if (desktop) void filters.load().then(refresh)
})

watch(
  page,
  (next, previous) => {
    twitchAccountsOpen.value = false
    kickAccountsOpen.value = false
    if (next === 'account') {
      accountOrigin = previous
      accountOriginChannel = selection.value?.channel
    }
    if (previous === 'live' && next !== 'live') blur()
  },
  { flush: 'sync' },
)

watch(
  access,
  async (next, previous) => {
    replaceReaders(next, previous)
    if (page.value !== 'account' && next.kind === 'viewer') twitchAccountsOpen.value = false
    await nextTick()
    if (!twitchAccountsOpen.value && !kickAccountsOpen.value) focusWorkspace()
  },
  { flush: 'sync' },
)

watch(
  kickAccess,
  (next, previous) => {
    replaceReaders(next, previous)
    if (kickAccountsOpen.value && page.value !== 'account' && next.kind === 'viewer')
      void closeKickAccount()
  },
  { flush: 'sync' },
)

watch([channels, access, kickAccess], ([saved, next, nextKick], [previous]) => {
  const origin = accountOriginChannel?.membershipId
  if (
    origin &&
    previous.some((item) => item.membershipId === origin) &&
    !saved.some((item) => item.membershipId === origin)
  )
    accountOriginChannel = undefined
  if (syncJoinedChannels(saved, next, nextKick)) void returnFromRemovedChat()
})

function navigate(to: Page) {
  searchOpen.value = false
  if (to === 'home') closePlayer()
  page.value = to
}

function joinChannel(login: string) {
  if (access.value.kind === 'cached') return

  showChat(login)
}

function showChat(target: string | ChannelProfile) {
  resumeChat(target)
  selection.value?.conversation.markRead()
}

function resumeChat(target: string | ChannelProfile) {
  open(
    target,
    typeof target === 'object' && target.platform === 'kick' ? kickAccess.value : access.value,
  )
  navigate('live')
}

function openKickLogin(login: string) {
  if (kickAccess.value.kind === 'cached') return openKickAccount()
  open(login, kickAccess.value)
  navigate('live')
  selection.value?.conversation.markRead()
}

function watchKickFromSearch(login: string) {
  searchOpen.value = false
  play({ platform: 'kick', login })
}

function closeStreamFromSearch() {
  searchOpen.value = false
  closePlayer()
}

function openSearchResult(profile: ChannelProfile) {
  if (
    isTwitchChannel(profile) ? access.value.kind !== 'viewer' : kickAccess.value.kind === 'cached'
  )
    return

  showChat(profile)
}

function openTwitchAccount() {
  accessOnOpen = access.value
  twitchAccountsOpen.value = true
}

function openKickAccount() {
  kickAccessOnOpen = kickAccess.value
  kickViewerOnOpen = kickAccount.status.value?.selected?.id
  kickAccountsOpen.value = true
}

async function closeKickAccount() {
  kickAccountsOpen.value = false
  const pending =
    kickAccount.consentPending.value || kickAccount.action.value === 'remove_kick_account'
  const changed =
    kickAccess.value !== kickAccessOnOpen ||
    kickAccount.status.value?.selected?.id !== kickViewerOnOpen
  await returnFromAccount(changed || pending)
}

function focusWorkspace() {
  if (search.value) search.value.focusSearch()
  else liveChat.value?.focusDraft()
}

async function closeTwitchAccount() {
  twitchAccountsOpen.value = false
  const pending = account.removing.value || account.consentPending.value
  await returnFromAccount(access.value !== accessOnOpen || pending)
}

async function returnFromAccount(changedOrPending: boolean) {
  if (!changedOrPending) return
  if (page.value === 'account' && !searchOpen.value) {
    if (accountOrigin === 'live') {
      if (accountOriginChannel) {
        resumeChat(accountOriginChannel)
      } else navigate('home')
    } else {
      navigate(accountOrigin === 'whisper' && !whisper.value ? 'home' : accountOrigin)
    }
  }

  await nextTick()
  focusWorkspace()
}

async function returnFromRemovedChat() {
  if (page.value !== 'live') return

  navigate('home')
  await nextTick()
  sidebar.value?.focusSearchButton()
}

function openChannel(selected: PreviewChannel) {
  channel.value = selected
  navigate('chat')
}
</script>

<style scoped>
.workspace {
  display: grid;
  grid-template-columns: var(--rail-width) minmax(0, 1fr);
  min-height: 0;
}
.workspace[data-view='conversation'] > .region {
  border-inline-start: 1px solid transparent;
}
.workspace.watching:not(.stacked) {
  grid-template-columns: var(--rail-width) minmax(0, 1fr) calc(
      var(--standalone-width) - var(--rail-width)
    );
  grid-template-areas: 'rail player chat';
}
.watching:not(.stacked) > .stream-pane {
  grid-area: player;
}
.watching:not(.stacked) > nav {
  grid-area: rail;
}
.watching:not(.stacked) > .region {
  grid-area: chat;
  border-inline-start: 1px solid var(--color-divider);
}
.workspace.stacked {
  grid-template-columns: var(--rail-width) minmax(0, 1fr);
  grid-template-rows: min(
      max(300px, calc((100vw - var(--rail-width)) * 9 / 16)),
      calc(100% - 11rem)
    ) minmax(0, 1fr);
}
.stacked > nav {
  grid-row: span 2;
}
@media (width < 460px), (height < 508px) {
  .workspace.stacked.watching-twitch {
    grid-template-rows: 5rem minmax(0, 1fr);
  }
}
</style>
