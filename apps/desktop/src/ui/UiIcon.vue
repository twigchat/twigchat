<template>
  <span aria-hidden="true" class="ui-icon" :class="{ 'remove-icon': name === 'remove' }"></span>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { icons, type IconName } from './icons'

const props = defineProps<{ name: IconName }>()
const mask = computed(() => `url("${icons[props.name]}")`)
</script>

<style scoped>
.ui-icon {
  display: inline-block;
  flex: none;
  width: 1em;
  height: 1em;
  background: currentColor;
  mask: v-bind(mask) center / contain no-repeat;
  pointer-events: none;
}
.remove-icon {
  width: 14px;
  height: 14px;
}
</style>
