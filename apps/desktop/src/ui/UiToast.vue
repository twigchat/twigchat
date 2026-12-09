<template>
  <aside v-if="!dismissed" class="toast" aria-label="Chat notification">
    <div class="toast-content">
      <p role="status">{{ message }}</p>
      <slot name="action" />
    </div>
    <UiIconButton icon="close" variant="on-accent" label="Dismiss notification" @click="dismiss" />
  </aside>
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'
import UiIconButton from './UiIconButton.vue'

const props = defineProps<{ message: string; context?: unknown }>()
const emit = defineEmits<{ dismiss: [] }>()
const dismissed = ref(false)
function dismiss() {
  dismissed.value = true
  emit('dismiss')
}
watch(
  () => [props.message, props.context],
  () => {
    dismissed.value = false
  },
  { flush: 'sync' },
)
</script>

<style scoped>
.toast {
  position: absolute;
  inset-block-start: 0;
  inset-inline: 0;
  z-index: var(--toast-layer);
  display: flex;
  align-items: flex-start;
  gap: var(--space-2);
  max-height: 50%;
  padding: var(--space-2) var(--space-3);
  border-radius: 0 0 var(--toast-radius) var(--toast-radius);
  background: var(--color-toast-surface);
  color: var(--color-toast-text);
  font-size: var(--text-small);
  overflow: auto;
}
.toast-content {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}
p {
  margin: 0;
  white-space: pre-wrap;
}
.toast-content :slotted(button) {
  margin-block-start: var(--space-2);
}
.toast > .icon-button {
  flex: none;
}
</style>
