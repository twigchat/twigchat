<template>
  <button type="button" class="ui-button" :class="variant ?? 'secondary'">
    <slot />
    <UiIcon
      v-if="variant === 'row' && $attrs['aria-expanded'] != null"
      class="disclosure"
      name="down"
    />
  </button>
</template>

<script setup lang="ts">
import UiIcon from './UiIcon.vue'

defineProps<{
  variant?:
    | 'primary'
    | 'secondary'
    | 'row'
    | 'text'
    | 'tile'
    | 'emoji-tile'
    | 'option'
    | 'on-accent'
    | 'caption'
}>()
</script>

<style scoped>
.ui-button {
  min-height: 2.25rem;
  padding: var(--space-1) var(--space-3);
  border: 1px solid var(--color-border);
  border-radius: var(--radius-control);
  background: var(--color-control);
  color: var(--color-text);
  font-size: var(--text-control);
  font-weight: 500;
  line-height: 1.3;
  cursor: pointer;
}

.ui-button:enabled:hover {
  background: var(--color-control-hover);
}

.ui-button.primary {
  border-color: transparent;
  background: var(--color-accent);
  color: var(--color-on-accent);
}

.ui-button.primary:enabled:hover {
  background: var(--color-accent-hover);
}
.ui-button.on-accent {
  border-color: var(--color-on-accent);
  background: transparent;
  color: var(--color-on-accent);
}
.ui-button.on-accent:enabled:hover,
.ui-button.on-accent:enabled:focus-visible {
  background: var(--color-on-accent-control-hover);
  outline-color: var(--color-on-accent);
}

.ui-button.secondary {
  border-color: var(--color-secondary-accent);
  color: var(--color-secondary-accent);
}

.ui-button.caption {
  min-height: 0;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--color-update-ready);
  font-size: var(--text-caption);
}

.ui-button.caption:enabled:hover {
  background: var(--color-update-hover);
  color: var(--color-on-accent);
}

.ui-button.row,
.ui-button.option,
.ui-button.text {
  border: 0;
  border-radius: 0;
  background: transparent;
  text-align: start;
}

.ui-button.option {
  min-height: 0;
  padding: var(--space-1) var(--space-2);
  border: 1px solid transparent;
  border-radius: var(--radius-control);
}

.ui-button.option[aria-selected='true'] {
  border-color: var(--color-accent);
  background: var(--color-control);
}

.ui-button.tile,
.ui-button.emoji-tile {
  display: grid;
  place-items: center;
  height: var(--emote-tile-size);
  min-width: 0;
  padding: var(--space-1);
  overflow: hidden;
  border-color: transparent;
  font-size: var(--text-caption);
}

.ui-button.emoji-tile {
  font-family: var(--font-ui);
  font-size: var(--emote-thumbnail-height);
  line-height: 1;
}

.ui-button.tile :deep(img) {
  --emote-display-height: var(--emote-thumbnail-height);
  height: var(--emote-display-height);
  max-width: 100%;
  object-fit: contain;
}

.ui-button.row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  width: 100%;
  padding: var(--space-3) var(--space-1);
  border-bottom: 1px solid var(--color-divider);
}

.ui-button.row:enabled:focus-visible {
  background-color: var(--color-control-hover);
}

.disclosure {
  margin-inline-start: auto;
}
.row[aria-expanded='true'] .disclosure {
  transform: rotate(180deg);
}

.ui-button.text {
  min-height: auto;
  padding: 0;
  color: var(--color-link);
  text-decoration: underline;
  text-underline-offset: 0.14em;
}

.ui-button.text:enabled:hover {
  background: transparent;
  color: var(--color-accent-hover);
}

.ui-button:enabled:active {
  filter: brightness(var(--control-pressed-brightness));
}

.ui-button:disabled {
  cursor: default;
}

.ui-button:disabled:not(.primary) {
  opacity: var(--control-disabled-opacity);
}

.ui-button.primary:disabled {
  background: var(--color-accent-disabled);
}
</style>
