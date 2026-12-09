<template>
  <Teleport v-if="target" :to="target">
    <div class="popup-backdrop" :inert="inactive || undefined" @click.self="emit('close')">
      <dialog ref="dialog" open role="dialog" :aria-label="title" :data-layout="layout">
        <header>
          <h2>{{ title }}</h2>
          <UiIconButton
            variant="quiet"
            icon="close"
            :label="`Close ${title}`"
            @click="emit('close')"
          />
        </header>
        <div class="dialog-body"><slot /></div>
      </dialog>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { inject, nextTick, onMounted, onUnmounted, useTemplateRef } from 'vue'
import UiIconButton from './UiIconButton.vue'
import { dialogRegionKey } from './dialogRegion'

defineProps<{ title: string; inactive?: boolean; layout?: 'fixed' | 'tall' }>()

const emit = defineEmits<{ close: [] }>()
const region = inject(dialogRegionKey)

if (!region) {
  throw new Error('Render AppDialog inside a DialogRegion.')
}

const { target, openDialogs } = region
const dialog = useTemplateRef<HTMLDialogElement>('dialog')
let opener: HTMLElement | null = null

onMounted(async () => {
  opener = document.activeElement instanceof HTMLElement ? document.activeElement : null
  openDialogs.value++
  document.addEventListener('keydown', onEscape)
  await nextTick()
  const initialFocus =
    dialog.value?.querySelector<HTMLElement>('[data-dialog-initial-focus]') ??
    dialog.value?.querySelector('button')
  initialFocus?.focus()
})

onUnmounted(async () => {
  document.removeEventListener('keydown', onEscape)
  openDialogs.value--
  await nextTick()

  if (
    opener?.isConnected &&
    !opener.closest('[inert]') &&
    document.activeElement === document.body
  ) {
    opener.focus()
  }
})

function onEscape(event: KeyboardEvent) {
  if (
    event.key === 'Escape' &&
    !event.defaultPrevented &&
    dialog.value?.parentElement === target.value?.lastElementChild
  ) {
    event.preventDefault()
    emit('close')
  }
}
</script>

<style scoped>
.popup-backdrop {
  position: absolute;
  inset: 0;
  display: grid;
  grid-template: minmax(0, 1fr) / minmax(0, 1fr);
  place-items: center;
  padding: var(--space-4);
  background: var(--color-scrim);
  pointer-events: auto;
}

dialog {
  position: static;
  width: min(25rem, 100%);
  max-width: 100%;
  max-height: 100%;
  margin: 0;
  padding: 0;
  overflow: auto;
  border: 1px solid var(--color-divider);
  border-radius: var(--radius-panel);
  background: var(--color-panel);
  color: var(--color-text);
  box-shadow: 0 0.75rem 3rem var(--color-scrim);
}

dialog[data-layout] {
  display: flex;
  flex-direction: column;
  height: min(28rem, 100%);
}

dialog[data-layout='tall'] {
  height: min(36rem, 100%);
}

dialog[data-layout] > header {
  flex: none;
}

dialog[data-layout] > .dialog-body {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
  overflow: auto;
}

header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--space-3) var(--space-4);
  border-bottom: 1px solid var(--color-divider);
}

h2 {
  margin: 0;
  font-size: var(--text-section);
  font-weight: 500;
}
.dialog-body {
  padding: var(--space-4);
}
@scope ([data-view='standard']) {
  dialog {
    box-shadow: none;
  }
  h2 {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  header .icon-button {
    flex: none;
  }
}
</style>
