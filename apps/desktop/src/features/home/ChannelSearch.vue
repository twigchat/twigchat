<template>
  <div class="channel-search">
    <form v-for="source in sources" :key="source" @submit.prevent="submit(source)">
      <label class="search-field">
        <UiIcon :name="source === 'twitch' ? 'twitch' : 'search'" />
        <input
          ref="search"
          :data-dialog-initial-focus="source === 'twitch' ? '' : undefined"
          :type="desktop ? 'text' : 'search'"
          v-model="queries[source].value"
          :aria-label="fieldLabel(source)"
          :placeholder="source === 'kick' ? 'Search Kick chats' : 'Search Twitch chats'"
          autocapitalize="none"
          spellcheck="false"
          autocomplete="off"
          @focus="activate(source)"
          @keydown="navigateMatches($event)"
        />
      </label>
      <UiButton
        v-if="desktop"
        variant="primary"
        type="submit"
        :disabled="platform !== source || !login || (!canOpenLogin && !savedMatch)"
      >
        {{
          source === 'twitch' || kickDirectoryKey ? 'Add' : playingKick ? 'Close stream' : 'Watch'
        }}
      </UiButton>
    </form>
    <div ref="resultsPane" class="search-results">
      <p
        v-if="
          desktop &&
          platform === 'twitch' &&
          !signedIn &&
          normalizedQuery &&
          !login &&
          !matchingChannels.length
        "
        role="status"
      >
        Use the channel's exact login, for example river_pond.
      </p>
      <ul
        v-if="desktop && matchingChannels.length"
        ref="matchesList"
        :aria-label="
          platform === 'kick'
            ? 'Matching Kick channels'
            : signedIn
              ? 'Matching Twitch channels'
              : 'Saved channels'
        "
      >
        <li v-for="(profile, index) in matchingChannels" :key="profile.id">
          <ChannelResultRow
            :channel="profile"
            :stream="
              platform === 'kick'
                ? kickDetails(profile)
                : signedIn
                  ? streams?.get(profile.id)
                  : undefined
            "
            @keydown="navigateMatches($event, index)"
            @click="openMatch(profile)"
          />
        </li>
      </ul>
      <template v-if="desktop && platform === 'kick'">
        <p v-if="!kickDirectoryKey" role="status">
          Enter an exact channel name to watch. Live Kick chat is unavailable on this PC.
        </p>
        <p v-else-if="kickSearch.kind === 'error'" role="status">
          Couldn't look up that Kick channel.
        </p>
        <p v-else-if="kickSearch.kind === 'searching'" role="status">Searching Kick…</p>
        <p v-else-if="normalizedQuery && !matchingChannels.length" role="status">
          Kick looks up exact channel names. Saved channels also match partial names.
        </p>
      </template>
      <template v-else-if="desktop && signedIn">
        <p v-if="twitchSearch.kind === 'ready' && !matchingChannels.length" role="status">
          No matching Twitch channels.
        </p>
        <p v-else-if="twitchSearch.kind === 'error'" role="status">
          {{
            matchingChannels.length
              ? "Couldn't search Twitch. Showing matching saved channels."
              : "Couldn't search Twitch. You can still try an exact login."
          }}
        </p>
        <p v-else-if="twitchSearch.kind === 'searching'" role="status">Searching Twitch…</p>
      </template>
      <template v-else-if="desktop">
        <p v-if="normalizedQuery && !matchingChannels.length" role="status">
          No matching saved channels.
        </p>
        <UiButton class="account-search" variant="text" @click="emit('account')">
          {{ guestAvailable ? 'Sign in to search Twitch' : 'Twitch account' }}
        </UiButton>
      </template>
      <ul v-else-if="results.length" ref="previewList">
        <li v-for="(channel, index) in results" :key="channel.login">
          <ChannelResultRow
            :channel="channel"
            :artwork="channel.artwork"
            :subtitle="`${channel.title} (${channel.category})`"
            :aria-label="`Open ${channel.login} preview`"
            @keydown="navigateMatches($event, index)"
            @click="emit('channel', channel)"
          >
            <span class="audience"
              ><b>{{ channel.audience.toLocaleString('en-US') }}</b> in chat</span
            >
          </ChannelResultRow>
        </li>
      </ul>
      <p v-else role="status">No matching channel previews.</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, useTemplateRef, watch } from 'vue'
import UiIcon from '../../ui/UiIcon.vue'
import UiButton from '../../ui/UiButton.vue'
import { previewChannels, type PreviewChannel } from '../preview/channels'
import ChannelResultRow from './ChannelResultRow.vue'
import {
  isJoinedChannel,
  type ChannelProfile,
  type JoinedChannel,
  type StreamingPlatform,
} from './useJoinedChannels'
import {
  channelMatches,
  useChannelSearch,
  type TwitchChannelResult,
} from './useTwitchChannelSearch'
import type { StreamDetails } from './channelStream'

const props = defineProps<{
  desktop: boolean
  viewerId?: string
  kickDirectoryKey?: string
  guestAvailable: boolean
  joinedChannels: JoinedChannel[]
  streams?: ReadonlyMap<string, StreamDetails>
  playingChannelKey?: string
}>()
const emit = defineEmits<{
  channel: [channel: PreviewChannel]
  join: [login: string]
  'open-joined': [channel: JoinedChannel]
  'open-result': [channel: ChannelProfile]
  'search-results': [channels: TwitchChannelResult[], requestOrder?: number]
  'watch-kick': [login: string]
  'join-kick': [login: string]
  'close-stream': []
  account: []
}>()
const sources = ['twitch', 'kick'] as const
const platform = ref<StreamingPlatform>('twitch')
const query = ref('')
const queries = { twitch: fieldQuery('twitch'), kick: fieldQuery('kick') }
const search = useTemplateRef('search')
const resultsPane = useTemplateRef('resultsPane')
watch([query, platform], () => {
  if (resultsPane.value) resultsPane.value.scrollTop = 0
})
const matchesList = useTemplateRef('matchesList')
const previewList = useTemplateRef('previewList')
const signedIn = computed(() => !!props.viewerId)
const normalizedQuery = computed(() => query.value.trim().toLowerCase())
const twitchSearch = useChannelSearch(
  () => query.value.trim(),
  () => (props.desktop && platform.value === 'twitch' ? props.viewerId : undefined),
  'twitch',
)
watch(twitchSearch, (state) => {
  if (state.kind === 'ready') emit('search-results', state.channels, state.requestOrder)
  else emit('search-results', [])
})
onBeforeUnmount(() => emit('search-results', []))
const canOpenLogin = computed(
  () => platform.value === 'kick' || signedIn.value || props.guestAvailable,
)
const login = computed(() => {
  const pattern = platform.value === 'kick' ? /^[a-z0-9_-]{1,25}$/ : /^[a-z0-9_]{1,25}$/

  return pattern.test(normalizedQuery.value) ? normalizedQuery.value : ''
})
const kickSearch = useChannelSearch(
  () => login.value,
  () => (props.desktop && platform.value === 'kick' ? props.kickDirectoryKey : undefined),
  'kick',
)
const activeSearch = computed(() =>
  platform.value === 'kick' ? kickSearch.value : twitchSearch.value,
)
function kickDetails(profile: ChannelProfile) {
  const result =
    kickSearch.value.kind === 'ready'
      ? kickSearch.value.channels.find((row) => row.id === profile.id)
      : undefined
  const saved = props.streams?.get(`kick:${profile.id}`)
  return saved?.live !== undefined || !result ? saved : { ...saved, ...result, live: result.isLive }
}
const results = computed(() =>
  previewChannels.filter(
    (channel) =>
      (channel.platform ?? 'twitch') === platform.value &&
      channel.login.includes(normalizedQuery.value),
  ),
)
const savedChannels = computed(() =>
  props.joinedChannels.filter((channel) => (channel.platform ?? 'twitch') === platform.value),
)
const matchingChannels = computed(() =>
  channelMatches(
    normalizedQuery.value,
    savedChannels.value,
    activeSearch.value.kind === 'ready' ? activeSearch.value.channels : [],
  ),
)
const savedMatch = computed(() =>
  savedChannels.value.find((channel) => channel.login === login.value),
)
const playingKick = computed(
  () => !!login.value && props.playingChannelKey === `kick:${login.value}`,
)

function fieldLabel(source: StreamingPlatform) {
  if (!props.desktop)
    return source === 'kick' ? 'Search Kick preview channels' : 'Search Twitch preview channels'
  if (source === 'kick') return 'Kick channel name'
  return signedIn.value ? 'Search Twitch channels' : 'Twitch channel login'
}

function activate(source: StreamingPlatform) {
  if (platform.value === source) return
  query.value = ''
  platform.value = source
}

function fieldQuery(source: StreamingPlatform) {
  return computed({
    get: () => (source === platform.value ? query.value : ''),
    set(value: string) {
      activate(source)
      query.value = value
    },
  })
}

function focusSearch() {
  search.value
    ?.find((input) => input.getAttribute('aria-label') === fieldLabel(platform.value))
    ?.focus()
}

function openMatch(channel: ChannelProfile) {
  if (isJoinedChannel(channel)) emit('open-joined', channel)
  else emit('open-result', channel)
}

function navigateMatches(event: KeyboardEvent, index = -1) {
  if (
    event.isComposing ||
    event.keyCode === 229 ||
    event.altKey ||
    event.ctrlKey ||
    event.metaKey ||
    event.shiftKey
  )
    return

  const count = props.desktop ? matchingChannels.value.length : results.value.length
  let next: number

  if (!count) return
  if (event.key === 'ArrowDown') next = Math.min(index + 1, count - 1)
  else if (event.key === 'ArrowUp') next = index < 0 ? count - 1 : index - 1
  else if (event.key === 'Escape' && index >= 0) next = -1
  else return

  event.preventDefault()
  if (next < 0) focusSearch()
  else (matchesList.value ?? previewList.value)?.children[next]?.querySelector('button')?.focus()
}

function submit(source: StreamingPlatform) {
  if (source !== platform.value || !props.desktop) return
  if (source === 'kick') {
    if (props.kickDirectoryKey && login.value) emit('join-kick', login.value)
    else if (playingKick.value) emit('close-stream')
    else if (login.value) emit('watch-kick', login.value)
  } else if (!signedIn.value && savedMatch.value) {
    emit('open-joined', savedMatch.value)
  } else if (canOpenLogin.value && login.value) {
    emit('join', login.value)
  }
}

defineExpose({ focusSearch })
</script>

<style scoped>
.channel-search {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}

.search-results {
  flex: 1;
  min-height: 0;
  overflow: auto;
  scrollbar-gutter: stable;
}

p {
  margin: var(--space-3) 0 0;
  color: var(--color-text-muted);
  font-size: var(--text-body);
}

form {
  display: flex;
  flex: none;
  gap: var(--space-2);
}

form .search-field {
  flex: 1 1 0;
  min-width: 0;
}

form + form {
  margin-block-start: var(--space-2);
}

.account-search {
  margin-block-start: var(--space-3);
}

ul {
  list-style: none;
  margin: var(--space-2) 0 0;
  padding: 0;
}

.audience {
  display: grid;
  flex: none;
  margin-inline-start: auto;
  color: var(--color-quiet);
  font-size: var(--text-caption);
  text-align: end;
}

.audience b {
  color: var(--color-positive-text);
  font-weight: 500;
}
</style>
