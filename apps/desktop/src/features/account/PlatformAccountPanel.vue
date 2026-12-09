<template>
  <div ref="panel" class="account-panel">
    <p v-if="screen === 'desktop-only'">
      Open the Twigchat desktop app to sign in with {{ platform }}.
    </p>
    <template v-else-if="screen === 'checking' || screen === 'unavailable'">
      <p role="status">
        {{
          screen === 'checking'
            ? 'Checking your saved account…'
            : "Couldn't check your saved account."
        }}
      </p>
      <div v-if="screen === 'unavailable'">
        <UiButton @click="emit('retry')">Try again</UiButton>
      </div>
    </template>
    <template v-else>
      <ul v-if="viewers.length" class="viewer-list" :aria-label="`Saved ${platform} accounts`">
        <li
          v-for="viewer in viewers"
          :key="viewer.id"
          class="viewer-row"
          :aria-current="viewer.id === activeId || undefined"
        >
          <div v-if="viewer.id === activeId" class="viewer-summary">
            <slot name="avatar" :viewer="viewer" />
            <strong>@{{ viewer.login }}</strong>
          </div>
          <UiButton
            v-else
            variant="row"
            class="viewer-summary"
            :aria-label="`Switch to @${viewer.login}`"
            :disabled="locked"
            @click="updateViewer($event, () => select(viewer.id))"
          >
            <slot name="avatar" :viewer="viewer" />
            <strong>@{{ viewer.login }}</strong>
          </UiButton>
          <div class="viewer-actions">
            <UiIconButton
              v-if="viewer.id === activeId"
              icon="signOut"
              variant="quiet"
              compact
              :label="`Sign out @${viewer.login}`"
              :disabled="locked"
              @click="updateViewer($event, () => select(null))"
            />
            <UiIconButton
              icon="remove"
              variant="quiet"
              compact
              :label="`Remove @${viewer.login}`"
              :disabled="locked"
              @click="updateViewer($event, () => remove(viewer.id))"
            />
          </div>
        </li>
      </ul>
      <p v-else-if="signInAvailable && !listError && screen !== 'retrying'">
        No saved {{ platform }} accounts.
      </p>
      <p v-if="screen === 'retrying'" role="status">
        Checking saved sign-in. Twigchat will try again automatically.
      </p>
      <slot />
      <p v-if="actionError" role="alert">{{ actionError }}</p>
      <template v-if="listError">
        <p role="alert">{{ listError }}</p>
        <UiButton @click="emit('reload')">Reload saved accounts</UiButton>
      </template>
      <template v-if="step.kind === 'waiting' || step.kind === 'cancelling'">
        <p role="status">{{ step.kind === 'waiting' ? step.notice : 'Cancelling sign-in…' }}</p>
        <template v-if="step.kind === 'waiting' && step.device">
          <UiQrCode :text="step.device.verificationUri" label="Twitch phone sign-in QR code" />
          <p>Or enter <strong>{{ step.device.userCode }}</strong> at twitch.tv/activate.</p>
        </template>
        <div>
          <UiButton :disabled="step.kind === 'cancelling'" @click="emit('cancel')">Cancel</UiButton>
        </div>
      </template>
      <p v-else-if="step.kind === 'error'" role="alert">{{ step.message }}</p>
      <div v-if="signInAvailable" class="viewer-footer">
        <UiButton variant="primary" :disabled="signInDisabled" @click="emit('signIn', 'clipboard')">
          Copy sign-in link
        </UiButton>
        <UiButton
          v-if="platform === 'Twitch'"
          :disabled="signInDisabled"
          @click="emit('signIn', 'qr')"
        >
          QR sign-in
        </UiButton>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, useTemplateRef } from 'vue'
import UiButton from '../../ui/UiButton.vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import UiQrCode from '../../ui/UiQrCode.vue'
import type { LinkDelivery, SignInStep } from './useBrowserSignIn'

const props = withDefaults(
  defineProps<{
    platform: 'Twitch' | 'Kick'
    screen:
      | SignInStep['kind']
      | 'desktop-only'
      | 'checking'
      | 'unavailable'
      | 'retrying'
      | 'signed-in'
    step: SignInStep
    activeId?: string
    viewers: { id: string; login: string; avatarUrl?: string }[]
    locked: boolean
    signInAvailable?: boolean
    actionError?: string
    listError?: string
    select: (id: string | null) => Promise<unknown>
    remove: (id: string) => Promise<unknown>
  }>(),
  { signInAvailable: true },
)
const emit = defineEmits<{ retry: []; reload: []; signIn: [delivery: LinkDelivery]; cancel: [] }>()
const signInDisabled = computed(() => props.locked || props.screen === 'retrying')
const panel = useTemplateRef('panel')

// A switch can replace the focused button, and a removal can remove its entire row.
async function updateViewer(event: MouseEvent, change: () => Promise<unknown>) {
  const button = event.currentTarget as HTMLButtonElement
  const row = button.closest('li')
  await change()
  await nextTick()
  if (!panel.value || document.activeElement !== document.body) return
  const fallback = row?.isConnected ? row : panel.value
  const target =
    button.isConnected && !button.disabled
      ? button
      : fallback.querySelector<HTMLButtonElement>('button:enabled')
  target?.focus({ preventScroll: true })
}
</script>

<style scoped>
.account-panel {
  container-type: inline-size;
  min-width: 0;
  display: grid;
  gap: var(--space-3);
}

.account-panel p,
:slotted(p) {
  margin: 0;
  color: var(--color-text-muted);
  font-size: var(--text-body);
}

.account-panel [role='alert'] {
  color: var(--color-error);
}

.account-panel [role='status'] {
  font-size: var(--text-caption);
}
.viewer-list {
  padding: 0;
  list-style: none;
  margin: 0;
}

.viewer-row {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-1) 0 var(--space-1) var(--space-3);
  border-bottom: 1px solid var(--color-divider);
}

.viewer-row[aria-current='true']::before {
  content: '';
  position: absolute;
  inset-block: var(--space-2);
  inset-inline-start: 0;
  width: 3px;
  border-radius: var(--radius-control);
  background: var(--color-accent);
}

.viewer-summary :deep(.avatar) {
  width: 2rem;
}

.viewer-row .viewer-summary {
  display: grid;
  grid-template-columns: 2rem minmax(0, 1fr);
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  min-height: 2.5rem;
  padding: 0;
  border: 0;
  text-align: start;
}

.viewer-summary strong {
  font-weight: 500;
  overflow-wrap: anywhere;
}

.viewer-actions,
.viewer-footer {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}

.viewer-footer {
  gap: var(--space-2);
  flex-wrap: wrap;
}
</style>
