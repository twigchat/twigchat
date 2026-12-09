<template>
  <template v-if="failedStack === stack">{{ stack.text }}</template>
  <span
    v-else
    class="stack"
    data-tooltip-stack
    role="img"
    :aria-label="stack.text"
    :data-tooltip="stack.layers.map((layer) => emoteTooltip(layer)).join('\n\n')"
  >
    <InlineEmote
      v-for="(layer, index) in stack.layers"
      :key="index"
      :emote="layer"
      @unavailable="failedStack = stack"
    />
  </span>
</template>

<script setup lang="ts">
import { shallowRef } from 'vue'
import { emoteTooltip } from './emoteTooltip'
import InlineEmote from './InlineEmote.vue'
import type { EmoteStack } from './messageFragment'

defineProps<{ stack: EmoteStack }>()
const failedStack = shallowRef<EmoteStack>()
</script>

<style scoped>
.stack {
  display: inline-block;
  position: relative;
  vertical-align: var(--chat-emote-inline-align);
}

.stack :deep(img) {
  display: block;
}

.stack :deep(img ~ img) {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
}
</style>
