<template>
  <div v-if="tip">
    <TooltipCard
      class="floating-card"
      :label="tip.label"
      :thumbnail="tip.thumbnail"
      @thumbnail-error="tip.thumbnail = ''"
    />
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import type { SidebarTooltip } from './sidebarTooltip'
import TooltipCard from './TooltipCard.vue'

const tip = ref<SidebarTooltip>()
function display(event: Event) {
  tip.value = (event as CustomEvent<SidebarTooltip>).detail
}
onMounted(() => window.addEventListener('sidebar-tooltip', display))
onUnmounted(() => window.removeEventListener('sidebar-tooltip', display))
</script>

<style scoped>
:global(html:has(.floating-card)) {
  background: transparent;
}
.floating-card {
  inset: 0;
  max-width: none;
  max-height: none;
  animation: none;
}
</style>
