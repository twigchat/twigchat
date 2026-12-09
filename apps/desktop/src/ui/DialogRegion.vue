<template>
  <div class="region">
    <div class="region-page" :inert="openDialogs > 0 ? true : undefined"><slot /></div>
    <div ref="target" class="region-popups"></div>
  </div>
</template>

<script setup lang="ts">
import { provide, ref, useTemplateRef } from 'vue'
import { dialogRegionKey } from './dialogRegion'

const target = useTemplateRef<HTMLElement>('target')
const openDialogs = ref(0)

defineExpose({ openDialogs })
provide(dialogRegionKey, { target, openDialogs })
</script>

<style scoped>
.region {
  position: relative;
  min-height: 0;
  min-width: 0;
}
.region-page {
  height: 100%;
  overflow: auto;
}
.region-popups {
  position: absolute;
  inset: 0;
  pointer-events: none;
}
</style>
