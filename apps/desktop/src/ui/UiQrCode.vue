<template>
  <img class="qr-code" :src="src" :alt="label" />
</template>

<script setup lang="ts">
import { computed } from 'vue'
import qrcode from 'qrcode-generator'

const props = defineProps<{ text: string; label: string }>()
const src = computed(() => {
  const qr = qrcode(0, 'M')
  qr.addData(props.text)
  qr.make()
  return qr.createDataURL(4)
})
</script>

<style scoped>
.qr-code {
  display: block;
  max-width: 100%;
  height: auto;
  image-rendering: pixelated;
}
</style>
