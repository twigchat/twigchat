<template>
  <PlatformAccountPanel
    platform="Twitch"
    :screen="screen.kind"
    :step="step"
    :active-id="activeId"
    :viewers="viewers"
    :locked="busy || removing || consentPending"
    :action-error="actionError || removalError"
    :list-error="listError"
    :select="select"
    :remove="removeViewer"
    @retry="account.observeAccount"
    @reload="reload"
    @sign-in="account.signIn"
    @cancel="account.cancelSignIn"
  >
    <template #avatar="{ viewer }"
      ><TwitchAvatar :user-id="viewer.id" :name="viewer.login"
    /></template>
    <p v-if="screen.kind === 'signed-in' && !screen.viewer.canWhisper">
      To enable whispers, use either sign-in button below and authorize this account again.
    </p>
  </PlatformAccountPanel>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import PlatformAccountPanel from './PlatformAccountPanel.vue'
import TwitchAvatar from './TwitchAvatar.vue'
import type { TwitchAccount } from './useTwitchAccount'
import { useSavedTwitchAccounts } from './useSavedTwitchAccounts'

const { account } = defineProps<{ account: TwitchAccount }>()
const { screen, step, consentPending, removing, removalError } = account
const activeId = computed(() => ('viewer' in screen.value ? screen.value.viewer?.id : undefined))
const { otherViewers, busy, listError, actionError, reload, select, remove } =
  useSavedTwitchAccounts(() => activeId.value)
const viewers = computed(() => {
  const active = 'viewer' in screen.value && screen.value.viewer
  return active ? [active, ...otherViewers.value] : otherViewers.value
})
function removeViewer(id: string) {
  return id === activeId.value ? account.removeAccount() : remove(id)
}
</script>
