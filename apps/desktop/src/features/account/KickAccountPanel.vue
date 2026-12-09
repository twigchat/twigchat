<template>
  <PlatformAccountPanel
    class="kick-account"
    platform="Kick"
    :screen="screen"
    :step="step"
    :active-id="status?.selected?.id"
    :viewers="viewers"
    :locked="!!action || consentPending"
    :sign-in-available="!!status?.configured"
    :action-error="error"
    :select="account.select"
    :remove="account.remove"
    @retry="account.reload"
    @sign-in="account.signIn"
    @cancel="account.cancelSignIn"
  >
    <template #avatar="{ viewer }"
      ><UiAvatar :name="viewer.login" :src="viewer.avatarUrl"
    /></template>
    <p v-if="status && !status.configured">Kick sign-in is unavailable.</p>
  </PlatformAccountPanel>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import UiAvatar from '../../ui/UiAvatar.vue'
import PlatformAccountPanel from './PlatformAccountPanel.vue'
import type { KickAccount } from './useKickAccount'

const { account } = defineProps<{ account: KickAccount }>()
const { status, step, action, error, consentPending } = account
const screen = computed(() => {
  if (!account.desktop) return 'desktop-only'
  if (!status.value) return error.value ? 'unavailable' : 'checking'
  return status.value.selected ? 'signed-in' : step.value.kind
})
const viewers = computed(() => {
  const selected = status.value?.selected
  const saved = status.value?.saved ?? []
  return selected ? [selected, ...saved.filter((viewer) => viewer.id !== selected.id)] : saved
})
</script>
