<template>
  <div ref="list" :id="id" role="listbox" :aria-label="label" class="suggestions">
    <UiButton
      v-for="(option, index) in matches"
      :key="option"
      :id="id + '-' + index"
      role="option"
      variant="option"
      tabindex="-1"
      :aria-selected="index === selected"
      @mousedown.prevent
      @click="emit('select', option)"
      ><slot :option="option">{{ option }}</slot></UiButton
    >
  </div>
</template>

<script setup lang="ts">
import { useTemplateRef, watchPostEffect } from 'vue'
import UiButton from '../../ui/UiButton.vue'

const props = defineProps<{
  id: string
  label: string
  matches: readonly string[]
  selected: number
}>()
const emit = defineEmits<{ select: [option: string] }>()
const list = useTemplateRef('list')

watchPostEffect(() => {
  list.value?.children[props.selected]?.scrollIntoView({ block: 'nearest' })
})
</script>

<style scoped>
.suggestions {
  display: grid;
  justify-self: start;
  max-width: 100%;
  max-height: min(8rem, 22vh);
  overflow-y: auto;
  padding: var(--space-1);
  border-radius: var(--radius-control);
  background: var(--color-panel);
}
</style>
