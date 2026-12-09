<template>
  <img
    class="chat-inline-emote"
    v-if="failed !== emote"
    v-emote-image="emote"
    :alt="emote.text"
    :data-tooltip="emoteTooltip(emote, provider)"
    :width="emote.width"
    :height="emote.height"
    @artwork-timeout="unavailable(emote)"
  />
  <template v-else>{{ emote.text }}</template>
</template>

<script setup lang="ts">
import { emoteTooltip } from './emoteTooltip'
import { shallowRef, type Directive } from 'vue'
import { loadEmoteImage, sameEmoteArtwork } from './emoteImage'
import type { EmoteFragment } from './messageFragment'

defineProps<{ emote: EmoteFragment; provider?: string }>()
const emit = defineEmits<{ unavailable: [] }>()
const failed = shallowRef<EmoteFragment>()

function unavailable(emote: EmoteFragment) {
  failed.value = emote
  emit('unavailable')
}

const vEmoteImage: Directive<HTMLImageElement, EmoteFragment> = (
  image,
  { value: emote, oldValue },
) => {
  if (sameEmoteArtwork(emote, oldValue ?? undefined)) return
  loadEmoteImage(image, emote, () => unavailable(emote))
}
</script>
