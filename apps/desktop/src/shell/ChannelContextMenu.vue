<template>
  <div
    ref="menu"
    role="menu"
    tabindex="-1"
    :aria-label="
      whisper
        ? `@${login} whisper actions`
        : `${login} ${preview ? 'preview actions' : 'chat actions'}`
    "
    class="channel-menu"
    :style="{ '--menu-x': `${x}px`, '--menu-y': `${y}px` }"
    @keydown="navigate"
    @focusout="onFocusOut"
  >
    <UiButton v-if="!whisper" role="menuitem" variant="row" @click="act({ type: 'play' })"
      >Open live<UiIcon name="play"
    /></UiButton>
    <UiButton role="menuitem" variant="row" class="leave-channel" @click="act({ type: 'leave' })"
      >{{ preview ? 'Leave preview' : 'Leave chat' }}<UiIcon name="signOut"
    /></UiButton>
    <UiButton v-if="playing" role="menuitem" variant="row" @click="act({ type: 'stop' })"
      >Close stream</UiButton
    >
    <UiButton v-if="preview" role="menuitem" variant="row" @click="act({ type: 'mark' })">{{
      unread ? 'Mark as read' : 'Mark unread'
    }}</UiButton>
    <div v-if="!whisper && !preview" role="group" aria-label="Stream links">
      <p class="group-label">Stream links</p>
      <UiButton
        v-for="link in streamLinks"
        :key="link.url"
        role="menuitem"
        variant="row"
        :data-tooltip="link.url"
        @click="act({ type: 'play', url: link.url })"
        >{{ link.url }}</UiButton
      >
      <UiButton role="menuitem" variant="row" @click="act({ type: 'manageLinks' })"
        >Manage stream links…</UiButton
      >
    </div>

    <div v-if="!whisper" role="group" aria-label="Channel preferences">
      <UiButton
        v-for="item in preferences"
        :key="item.preference"
        role="menuitemcheckbox"
        variant="row"
        :aria-checked="item.checked"
        :aria-description="item.hint"
        :disabled="preview"
        :data-tooltip="preview ? 'Preview only' : item.hint"
        @click="act({ type: 'togglePreference', preference: item.preference })"
      >
        {{ item.label }}
      </UiButton>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, useTemplateRef } from 'vue'
import UiIcon from '../ui/UiIcon.vue'
import UiButton from '../ui/UiButton.vue'
import type { ChannelMenuAction, ChannelMenuProps } from './channelMenu'

const props = defineProps<ChannelMenuProps>()
const emit = defineEmits<{ action: [action: ChannelMenuAction] }>()
function act(action: ChannelMenuAction) {
  emit('action', action)
}
const menu = useTemplateRef<HTMLElement>('menu')
const preferences = computed(
  () =>
    [
      {
        preference: 'keepConnection',
        label: 'Keep connection',
        checked: props.keepConnection,
        hint: 'Off by default. Receive chat messages and mentions only while this chat is open. Turn on to keep receiving them after switching away. Go-live alerts work either way.',
      },
      {
        preference: 'mentionSoundsMuted',
        label: 'Mention sounds',
        checked: !props.mentionSoundsMuted,
        hint: 'Play a sound when another chatter mentions you in this channel',
      },
      {
        preference: 'goLiveMuted',
        label: 'Go-live notifications',
        checked: !props.goLiveMuted,
        hint: "Notify when this channel starts a broadcast while you're signed in",
      },
      {
        preference: 'categoryChangeNotifications',
        label: 'Category change notifications',
        checked: props.categoryChangeNotifications,
        hint: 'Notify when this channel changes category during a live broadcast',
      },
      {
        preference: 'localSlowMode',
        label: 'Local slow mode',
        checked: props.localSlowMode,
        hint: 'Hide near-identical messages from the same sender in this chat',
      },
    ] as const,
)

onMounted(() => {
  menu.value?.focus({ preventScroll: true })
  document.addEventListener('pointerdown', onOutsidePress)
})

onUnmounted(() => document.removeEventListener('pointerdown', onOutsidePress))

function onOutsidePress(event: PointerEvent) {
  if (event.target instanceof Node && !menu.value?.contains(event.target)) {
    act({ type: 'close', restoreFocus: false })
  }
}

function onFocusOut(event: FocusEvent) {
  if (event.relatedTarget instanceof Node && !menu.value?.contains(event.relatedTarget)) {
    act({ type: 'close', restoreFocus: false })
  }
}

function navigate(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    act({ type: 'close', restoreFocus: true })

    return
  }

  if (!menu.value || !['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) {
    return
  }

  event.preventDefault()

  const items = Array.from(menu.value.querySelectorAll<HTMLButtonElement>('button:enabled'))
  const current = items.findIndex((item) => item === document.activeElement)
  const offset = event.key === 'ArrowUp' ? -1 : 1
  const index = (current + offset + items.length) % items.length

  if (event.key === 'Home') {
    items[0].focus()
  } else if (event.key === 'End' || (current === -1 && event.key === 'ArrowUp')) {
    items[items.length - 1].focus()
  } else {
    items[index].focus()
  }
}
</script>

<style scoped>
.channel-menu {
  position: fixed;
  z-index: 1;
  --menu-top: max(var(--title-bar-height), var(--menu-y));
  left: clamp(var(--space-1), var(--menu-x), calc(100vw - 13rem - var(--space-1)));
  top: var(--menu-top);
  transform: translateY(min(0px, calc(100dvh - var(--menu-top) - 100% - var(--space-1))));
  width: 13rem;
  max-height: calc(100dvh - var(--title-bar-height) - 2 * var(--space-1));
  overflow-y: auto;
  padding: var(--space-1);
  border: 1px solid var(--color-divider);
  border-radius: var(--radius-control);
  background: var(--color-panel);
}

/* The labels share a left edge. Trailing icons and checks share the right edge. */
.channel-menu .ui-button.row {
  max-width: 100%;
  overflow-wrap: anywhere;
  min-height: 32px;
  font-weight: 400;
  padding: var(--space-1) var(--space-2);
  gap: var(--space-2);
  border: 0;
  color: var(--color-text);
}

.channel-menu [role='group'] {
  margin-block-start: var(--space-1);
  padding-block-start: var(--space-1);
  border-block-start: 1px solid var(--color-divider);
}

.channel-menu .group-label {
  margin: 0;
  color: var(--color-text-muted);
  padding: var(--space-1) var(--space-2) 0;
  font-size: var(--text-caption);
}

.channel-menu [aria-label='Stream links'] .ui-button[data-tooltip] {
  padding-inline-end: var(--space-1);
}

.channel-menu .ui-icon {
  font-size: 14px;
  margin-inline-start: auto;
  color: var(--color-text-muted);
}
.channel-menu [role='menuitemcheckbox'] {
  position: relative;
}

.channel-menu [role='menuitemcheckbox']::after {
  content: '';
  flex: 0 0 14px;
  height: 14px;
  margin-inline-start: auto;
  border: 1px solid var(--color-text-muted);
  border-radius: 2px;
  background: var(--color-field);
}

.channel-menu [aria-checked='true']::after {
  border-color: var(--color-accent);
  background: var(--color-accent);
}

.channel-menu [aria-checked='true']::before {
  content: '';
  position: absolute;
  inset-inline-end: calc(var(--space-2) + 3px);
  top: 50%;
  width: 8px;
  height: 5px;
  border-inline-start: 2px solid var(--color-on-accent);
  border-block-end: 2px solid var(--color-on-accent);
  transform: translateY(-70%) rotate(-45deg);
}
</style>
