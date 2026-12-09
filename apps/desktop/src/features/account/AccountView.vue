<template>
  <main class="account-page">
    <h1>Account</h1>
    <div class="account-identity">
      <TwitchAvatar v-if="viewer" :user-id="viewer.id" :name="viewer.login" />
      <UiAvatar v-else name="Twitch" placeholder="twitch" />
      <div>
        <strong>{{ viewer ? `@${viewer.login}` : 'Twitch account' }}</strong>
        <p>{{ accountLabel }}</p>
      </div>
    </div>

    <div class="account-identity">
      <UiAvatar v-if="kickViewer" :name="kickViewer.login" :src="kickViewer.avatarUrl" />
      <UiAvatar v-else name="Kick" placeholder="kick" />
      <div>
        <strong>{{ kickViewer ? `@${kickViewer.login}` : 'Kick account' }}</strong>
        <p>{{ kickViewer ? 'Kick' : 'Signed out' }}</p>
      </div>
    </div>
    <div class="account-menu">
      <UiButton
        v-for="item in sections"
        :key="item.title"
        variant="row"
        @click="openSection(item.title)"
      >
        <UiIcon :name="item.icon" class="menu-icon" />
        {{ item.title }}
        <UiIcon name="chevron" class="menu-chevron" />
      </UiButton>
    </div>

    <AppDialog v-if="section" :title="section" @close="section = null">
      <ChatSettingsForm v-if="section === 'Settings'" @close="section = null" />
      <ChatFilterSettings v-else-if="section === 'Message filters'" list="terms" />
      <ChatFilterSettings v-else-if="section === 'User filters'" list="users" />
      <UserScriptsForm v-else-if="section === 'User scripts'" />
      <ChatStatisticsPanel v-else-if="section === 'Statistics'" />
      <AccountGuides v-else-if="section === 'Guides'" :channels="channels" />
    </AppDialog>
  </main>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import AppDialog from '../../ui/AppDialog.vue'
import UiIcon from '../../ui/UiIcon.vue'
import UiButton from '../../ui/UiButton.vue'
import AccountGuides from './AccountGuides.vue'
import type { JoinedChannel } from '../home/useJoinedChannels'
import ChatStatisticsPanel from './ChatStatisticsPanel.vue'
import TwitchAvatar from './TwitchAvatar.vue'
import UiAvatar from '../../ui/UiAvatar.vue'
import ChatSettingsForm from '../settings/ChatSettingsForm.vue'
import UserScriptsForm from '../settings/UserScriptsForm.vue'
import ChatFilterSettings from '../settings/ChatFilterSettings.vue'
import type { TwitchAccount } from './useTwitchAccount'
import type { KickViewer } from './useKickAccount'

const sections = [
  { title: 'Twitch accounts', icon: 'twitch' },
  { title: 'Kick accounts', icon: 'account' },
  { title: 'Message filters', icon: 'filters' },
  { title: 'User filters', icon: 'account' },
  { title: 'User scripts', icon: 'play' },
  { title: 'Statistics', icon: 'statistics' },
  { title: 'Guides', icon: 'notepad' },
  { title: 'Settings', icon: 'settings' },
] as const

const { account, channels, kickViewer } = defineProps<{
  account: TwitchAccount
  channels: JoinedChannel[]
  kickViewer?: KickViewer | null
}>()
const emit = defineEmits<{ twitchAccounts: []; kickAccounts: [] }>()
const { screen } = account
const section = ref<Exclude<
  (typeof sections)[number]['title'],
  'Twitch accounts' | 'Kick accounts'
> | null>(null)

function openSection(title: (typeof sections)[number]['title']) {
  if (title === 'Twitch accounts') emit('twitchAccounts')
  else if (title === 'Kick accounts') emit('kickAccounts')
  else section.value = title
}

const viewer = computed(() => ('viewer' in screen.value ? screen.value.viewer : null))
const accountLabel = computed(() => {
  switch (screen.value.kind) {
    case 'signed-in':
      return 'Twitch'
    case 'checking':
      return 'Checking saved sign-in…'
    case 'retrying':
      return 'Waiting to verify saved sign-in'
    case 'unavailable':
      return 'Account check unavailable'
    case 'desktop-only':
      return 'Desktop sign-in'
    case 'waiting':
    case 'cancelling':
      return 'Sign-in in progress'
    default:
      return 'Signed out'
  }
})
</script>

<style scoped>
.account-page {
  min-width: 0;
  overflow: auto;
  padding: var(--space-6);
}

.account-page h1 {
  margin: 0 0 var(--space-6);
  line-height: 2rem;
  letter-spacing: -0.02em;
  font-size: var(--text-heading);
  font-weight: 500;
}

.account-identity {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  padding-bottom: var(--space-6);
}

.account-identity > .avatar {
  width: 3rem;
}

.account-identity strong {
  overflow-wrap: anywhere;
  font-weight: 500;
}

.account-identity p {
  margin: 0;
  color: var(--color-text-muted);
  font-size: var(--text-caption);
}

.account-menu {
  display: grid;
  border-block-start: 1px solid var(--color-divider);
}

.menu-chevron {
  margin-inline-start: auto;
}
.menu-icon {
  color: var(--color-secondary-accent);
}
.account-identity > div {
  min-width: 0;
  overflow-wrap: anywhere;
}
.account-identity strong {
  font-size: var(--text-control);
}
</style>
