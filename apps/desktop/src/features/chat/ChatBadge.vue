<template>
  <span class="chat-badge" :class="{ 'kick-moderator': kickModerator }" :data-tooltip="title">
    <img v-if="artwork" :key="artwork.src" :src="artwork.src" :alt="title" />
    <span v-else class="badge-label">{{ label }}</span>
  </span>
</template>

<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{
  badge: string
  artwork?: { title: string; src: string }
  text?: string
  kickModerator?: boolean
}>()
const label = computed(() => {
  if (props.text) return props.text
  const set = props.badge.split('/')[0].replaceAll('-', ' ')

  if (set === 'vip') return 'VIP'

  return set.charAt(0).toUpperCase() + set.slice(1)
})
const title = computed(() =>
  props.kickModerator ? 'Moderator' : props.artwork?.title || `${label.value} (${props.badge})`,
)
</script>

<style scoped>
.chat-badge {
  display: inline-block;
  max-inline-size: 12ch;
  vertical-align: text-bottom;
  line-height: var(--chat-badge-size);
}

img {
  display: block;
  width: var(--chat-badge-size);
  height: var(--chat-badge-size);
}

.badge-label {
  display: block;
  overflow: hidden;
  padding-inline: var(--space-1);
  border-radius: var(--radius-control);
  background: var(--color-chat-badge-surface);
  color: var(--color-chat-badge-label);
  font-size: calc(var(--text-caption) * var(--chat-font-scale, 1));
  text-overflow: ellipsis;
  white-space: nowrap;
}
.kick-moderator .badge-label {
  background: var(--color-kick-moderator-badge);
  color: var(--color-kick-moderator-label);
}
</style>
