<template>
  <button
    type="button"
    class="icon-button"
    :class="[variant, { compact, large }]"
    :aria-label="label"
    :data-tooltip="label"
  >
    <UiIcon :name="icon" />
  </button>
</template>

<script setup lang="ts">
import UiIcon from './UiIcon.vue'
import type { IconName } from './icons'

defineProps<{
  icon: IconName
  label: string
  variant?: 'quiet' | 'primary' | 'secondary' | 'on-accent'
  compact?: boolean
  large?: boolean
}>()
</script>

<style scoped>
.icon-button {
  display: inline-grid;
  place-items: center;
  width: 2rem;
  height: 2rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-control);
  background: var(--color-control);
  color: var(--color-text);
  cursor: pointer;
}

.compact {
  width: 1.75rem;
  height: 1.75rem;
}

.large {
  width: 3rem;
  height: 3rem;
  font-size: 150%;
}

.quiet {
  background: transparent;
  color: var(--color-text-muted);
}
.primary {
  background: var(--color-accent);
  color: var(--color-on-accent);
}
.icon-button:enabled:hover,
.quiet:enabled:focus-visible {
  background: var(--color-control-hover);
  color: var(--color-text);
}
.primary:enabled:hover {
  background: var(--color-accent-hover);
  color: var(--color-on-accent);
}
.secondary {
  background: var(--color-secondary-accent);
  color: var(--color-on-secondary-accent);
}
.secondary:enabled:hover {
  background: var(--color-secondary-accent-hover);
  color: var(--color-on-secondary-accent);
}
.on-accent {
  background: transparent;
  color: var(--color-on-accent);
}
.on-accent:enabled:hover,
.on-accent:enabled:focus-visible {
  background: var(--color-on-accent-control-hover);
  color: var(--color-on-accent);
  outline-color: var(--color-on-accent);
}
.icon-button:disabled {
  cursor: default;
}

.icon-button:disabled:not(.primary) {
  opacity: var(--control-disabled-opacity);
}

.primary:disabled {
  background: var(--color-accent-disabled);
}
</style>
