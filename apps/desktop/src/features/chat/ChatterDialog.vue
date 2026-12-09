<template>
  <AppDialog
    :title="profile?.displayName || user.senderName"
    :layout="!kick && channel ? 'tall' : undefined"
    @close="emit('close')"
  >
    <div class="chatter">
      <div class="identity">
        <UiAvatar :name="user.senderName" :src="avatar" :preview-src="avatarPreview" />
        <div>
          <strong v-if="login">@{{ login }}</strong>
          <p v-if="user.senderId || profile?.id">
            {{ kick ? 'Kick' : 'Twitch' }} ID {{ user.senderId || profile?.id }}
          </p>
          <p v-if="profile?.createdAt">Joined {{ date.format(new Date(profile.createdAt)) }}</p>
          <p v-if="profile?.broadcasterType">{{ profile.broadcasterType }}</p>
        </div>
      </div>
      <p v-if="profile?.description">{{ profile.description }}</p>
      <p v-if="profileError" role="status">Twitch profile details are unavailable.</p>
      <div v-if="login && (showWhisper || filters)" class="actions">
        <UiButton
          v-if="showWhisper"
          variant="primary"
          :disabled="whisperPending"
          @click="startWhisper"
        >
          Whisper
        </UiButton>
        <UiButton
          v-if="filters"
          :disabled="blocked || filters.busy.value || !filters.saved.value"
          data-tooltip="Block user in Twigchat"
          @click="block"
        >
          {{ blocked ? 'In blocked users' : 'Block user' }}
        </UiButton>
      </div>
      <p v-if="whisperError" role="alert">{{ whisperError }}</p>
      <p v-if="filters?.error.value" role="alert">{{ filters.error.value }}</p>
      <ChatterHistory
        v-if="history"
        :key="history.channel.login + '/' + history.login"
        class="profile-history"
        v-bind="history"
        :user="user"
        @mention="emit('mention', $event)"
      />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { computed, inject, onScopeDispose, ref, shallowRef, watch, watchEffect } from 'vue'
import { kickProfileAvatarsKey, profileAvatarsKey } from '../account/profileAvatars'
import { chatFiltersKey } from '../settings/chatFilters'
import { whisperActionsKey } from '../whispers/useWhispers'
import AppDialog from '../../ui/AppDialog.vue'
import UiAvatar from '../../ui/UiAvatar.vue'
import UiButton from '../../ui/UiButton.vue'
import ChatterHistory from './ChatterHistory.vue'
import type { Chatter, ChannelHistory } from './conversation'

interface Profile {
  id: string
  displayName: string
  login: string
  description: string
  createdAt: string
  broadcasterType: string
  profileImageUrl: string
}

const props = defineProps<{
  user: Chatter
  channel?: ChannelHistory
  viewerId?: string
  kick?: boolean
}>()
const emit = defineEmits<{ close: []; mention: [login: string] }>()
const profile = shallowRef<Profile>()
const profileError = ref(false)
const whispers = inject(whisperActionsKey, undefined)
const showWhisper = computed(() => !props.kick && !!whispers)
const whisperPending = ref(false)
const whisperError = ref('')
const whisperLookup = new AbortController()
onScopeDispose(() => whisperLookup.abort())
const date = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' })
const photos = inject(profileAvatarsKey, undefined)
const kickPhotos = inject(kickProfileAvatarsKey, undefined)
const avatar = computed(() =>
  props.kick
    ? props.user.senderAvatarUrl || kickPhotos?.url(props.user.senderId)
    : profile.value?.profileImageUrl || photos?.url(props.user.senderId),
)
const avatarPreview = computed(() => {
  const src = avatar.value
  if (!src) return

  if (props.kick)
    return src.replace(
      /^(https:\/\/files\.kick\.com\/images\/user\/\d+\/profile_image\/conversion\/[^/?#]+)-(?:thumb|medium)(?=\.webp(?:[?#]|$))/i,
      '$1-fullsize',
    )

  if (!src.startsWith('https://static-cdn.jtvnw.net/')) return src

  return src.replace(/-(\d+)x(\d+)(?=\.[a-z]+(?:[?#]|$))/i, (size, width, height) =>
    Number(width) < 300 && Number(height) < 300 ? '-300x300' : size,
  )
})
watchEffect((cleanup) => {
  const user = props.user
  if (props.kick && kickPhotos && user.senderId && !user.senderAvatarUrl) {
    cleanup(kickPhotos.show(user.senderId))
  }
})
const filters = inject(chatFiltersKey, undefined)
const login = computed(() => {
  const value = profile.value?.login || props.user.senderLogin || props.user.senderName
  const valid = props.kick ? /^[a-z0-9_-]+$/i : /^[a-z0-9_]{1,25}$/i
  return valid.test(value) ? value.toLowerCase() : undefined
})
const history = computed(() => {
  const { kick, channel } = props

  if (!kick && channel && login.value) return { channel, login: login.value }
})
const blocked = computed(() =>
  filters?.saved.value?.users.some((user) => user.toLowerCase() === login.value),
)

async function startWhisper() {
  if (!whispers || !login.value || whisperPending.value) return

  const { signal } = whisperLookup
  whisperPending.value = true
  whisperError.value = ''
  try {
    const thread = await whispers.resolve(login.value, signal)
    if (!thread || signal.aborted) return

    emit('close')
    whispers.open(thread.id)
  } catch (error) {
    if (!signal.aborted)
      whisperError.value = typeof error === 'string' ? error : "Couldn't open this Twitch whisper."
  } finally {
    whisperPending.value = false
  }
}

function block() {
  const saved = filters?.saved.value
  if (saved && login.value && !blocked.value)
    void filters?.save({ ...saved, users: [...saved.users, login.value] })
}

watch(
  () => [props.viewerId, props.user.senderId, props.user.senderLogin] as const,
  async ([viewerId, userId, senderLogin], _, onCleanup) => {
    let current = true
    onCleanup(() => {
      current = false
    })
    profile.value = undefined
    profileError.value = false
    if (props.kick || !viewerId || (!userId && !senderLogin)) return

    try {
      const result = await invoke<Profile | null>('get_chatter_profile', {
        viewerId,
        userId: userId || null,
        login: userId ? null : senderLogin,
      })
      if (current) profile.value = result ?? undefined
    } catch {
      if (current) profileError.value = true
    }
  },
  { immediate: true },
)
</script>

<style scoped>
.chatter {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-block-size: 0;
  gap: var(--space-3);
  font-size: var(--text-control);
  overflow-wrap: anywhere;
}
.chatter > :not(.profile-history) {
  flex: none;
}
.profile-history {
  flex: 1;
  min-block-size: 0;
}
.identity {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}
.identity > div {
  min-width: 0;
}
.actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}
.actions > * {
  flex: 1;
}
p {
  margin: 0;
}
.identity p {
  color: var(--color-text-muted);
}
</style>
