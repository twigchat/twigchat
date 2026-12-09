<template>
  <button
    type="button"
    :disabled="!nativeWindow"
    class="caption-button"
    :class="{ close }"
    :data-tooltip="label"
    :aria-label="label"
  >
    <span class="caption-icon" aria-hidden="true"></span>
  </button>
</template>

<script setup lang="ts">
import { isTauri } from '@tauri-apps/api/core'
import { computed } from 'vue'

const props = defineProps<{
  label: string
  icon: string
  close?: boolean
}>()

const iconMask = computed(() => `url("${props.icon}")`)
const nativeWindow = isTauri()
</script>

<style scoped>
.caption-button {
  display: grid;
  place-items: center;
  width: 46px;
  height: 100%;
  padding: 0;
  border: 0;
  background: var(--color-caption);
  color: var(--color-caption-text);
  forced-color-adjust: none;
}

.caption-button:enabled:hover {
  background: var(--color-caption-hover);
  color: var(--color-caption-hover-text);
}

.caption-button.close:enabled:hover {
  background: var(--color-caption-close-hover);
}

.caption-icon {
  width: 11px;
  height: 11px;
  background: currentColor;
  mask: v-bind(iconMask) center / contain no-repeat;
  pointer-events: none;
}
</style>
