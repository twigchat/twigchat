<template>
  <div class="suggestions">
    <div
      :id="id"
      ref="list"
      role="listbox"
      aria-label="Emote suggestions"
      aria-orientation="horizontal"
      class="matches"
    >
      <div
        v-for="(emote, index) in matches"
        :key="emote.text"
        :id="id + '-' + index"
        role="option"
        data-emote-preview-group
        :aria-label="emote.text"
        :aria-selected="index === selected"
        :data-tooltip="emoteTooltip(emote)"
        @mousedown.prevent
        @click="emit('select', index)"
      >
        <InlineEmote :emote="emote" />
      </div>
    </div>
    <span class="name">{{ matches[selected].text }}</span>
  </div>
</template>

<script setup lang="ts">
import { useTemplateRef, watchPostEffect } from 'vue'
import { emoteTooltip } from './emoteTooltip'
import InlineEmote from './InlineEmote.vue'
import type { EmoteFragment } from './messageFragment'

const props = defineProps<{ id: string; matches: readonly EmoteFragment[]; selected: number }>()
const emit = defineEmits<{ select: [index: number] }>()
const list = useTemplateRef('list')

watchPostEffect(() => {
  list.value?.children[props.selected]?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
})
</script>

<style scoped>
.suggestions {
  display: grid;
  justify-self: start;
  max-width: 100%;
  min-width: 0;
  gap: var(--space-1);
  padding: var(--space-1);
  border-radius: var(--radius-control);
  background: var(--color-panel);
}
.matches {
  display: flex;
  gap: var(--space-1);
  overflow-x: auto;
}
[role='option'] {
  flex: none;
  padding: var(--space-1);
  border: 1px solid transparent;
  border-radius: var(--radius-control);
  cursor: pointer;
}
[aria-selected='true'] {
  border-color: var(--color-accent);
  background: var(--color-control);
}
.name {
  padding-inline: var(--space-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--text-caption);
}
</style>
