<template>
  <img
    v-if="failedSource !== src"
    class="chat-gif"
    :src="src"
    :alt="caption"
    :data-tooltip="caption"
    loading="lazy"
    decoding="async"
    referrerpolicy="no-referrer"
    @error="failedSource = src"
    @artwork-timeout="failedSource = src"
  />
  <template v-else>{{ caption }}</template>
</template>

<script setup lang="ts">
import { ref } from 'vue'

defineProps<{ src: string; caption: string }>()
const failedSource = ref<string>()
</script>

<style scoped>
.chat-gif {
  width: var(--chat-gif-width);
  aspect-ratio: auto var(--chat-gif-aspect-ratio);
  object-fit: contain;
  object-position: left bottom;
  vertical-align: var(--chat-emote-inline-align);
}
</style>
