<template>
  <div ref="element" class="tooltip" role="tooltip">
    <span v-for="(line, index) in label.split('\n')" :key="index">{{ line }}</span>
    <div v-if="artwork?.length" class="artwork-preview">
      <img
        v-for="(art, index) in artwork"
        :key="index"
        :src="art.src"
        :class="{ 'avatar-preview': art.avatar }"
        alt=""
        referrerpolicy="no-referrer"
        @load="emit('resize')"
        @error="fallback($event, art.fallback)"
      />
    </div>
    <img
      v-if="thumbnail"
      :src="thumbnail"
      alt=""
      width="240"
      height="135"
      referrerpolicy="no-referrer"
      @error="emit('thumbnailError')"
    />
  </div>
</template>

<script setup lang="ts">
import { useTemplateRef } from 'vue'

export interface TooltipArtwork {
  src: string
  fallback: string
  avatar?: boolean
}

defineProps<{
  label: string
  artwork?: TooltipArtwork[]
  thumbnail?: string
}>()
const emit = defineEmits<{ resize: []; thumbnailError: [] }>()
const element = useTemplateRef('element')
defineExpose({ element })

function fallback(event: Event, url: string) {
  const img = event.currentTarget as HTMLImageElement
  if (img.src !== url) img.src = url
}
</script>

<style scoped>
.tooltip {
  position: fixed;
  z-index: 1000;
  display: grid;
  gap: var(--space-2);
  max-width: min(20rem, calc(100vw - 12px));
  max-height: calc(100dvh - 12px);
  overflow: hidden;
  padding: var(--space-2) var(--space-3);
  border: 1px solid var(--color-tooltip-border);
  border-radius: var(--tooltip-radius);
  background: var(--color-tooltip-surface);
  color: var(--color-tooltip-description);
  font-size: var(--text-caption);
  white-space: pre-line;
  overflow-wrap: anywhere;
  pointer-events: none;
}
.tooltip > img {
  display: block;
  max-width: 100%;
  height: auto;
  aspect-ratio: 16 / 9;
}
.tooltip > span:first-child {
  color: var(--color-tooltip-title);
  font-weight: 500;
}
.tooltip:has(> span:nth-child(2)) > span:first-child {
  font-size: var(--text-control);
}
.artwork-preview {
  display: grid;
  place-items: center;
  justify-self: center;
}
.artwork-preview img {
  grid-area: 1 / 1;
  max-width: min(16rem, 60vw);
  max-height: min(12rem, 32vh);
  object-fit: contain;
}
.artwork-preview img ~ img {
  width: 100%;
  height: 100%;
}
.artwork-preview .avatar-preview {
  width: min(var(--tooltip-avatar-preview-size), 60vw, 42dvh);
  max-height: none;
  aspect-ratio: 1;
}
@media (prefers-reduced-motion: no-preference) {
  .tooltip {
    animation: surface-appear var(--surface-fade-duration) ease-out;
  }
}
</style>
