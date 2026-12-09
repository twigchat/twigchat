<template>
  <span class="reply-context" :data-tooltip="parent.text">Replying to {{ parent.senderName }}</span>
</template>

<script setup lang="ts">
import type { ReplyParent } from './conversation'
defineProps<{ parent: ReplyParent }>()
</script>

<style scoped>
.reply-context {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--color-text-muted);
  font-size: calc(var(--text-caption) * var(--chat-font-scale, 1));
}
</style>
