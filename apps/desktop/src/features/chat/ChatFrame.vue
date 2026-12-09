<template>
  <main class="chat" :aria-label="label">
    <UiToast
      v-if="notice"
      :message="notice"
      :context="noticeKey"
      @dismiss="emit('notice-dismissed')"
    >
      <template v-if="noticeAction" #action>
        <UiButton variant="on-accent" @click="emit('notice-action')">{{ noticeAction }}</UiButton>
      </template>
    </UiToast>
    <slot />
  </main>
</template>

<script setup lang="ts">
import UiToast from '../../ui/UiToast.vue'
import UiButton from '../../ui/UiButton.vue'

defineProps<{ label: string; notice?: string; noticeKey?: unknown; noticeAction?: string }>()
const emit = defineEmits<{ 'notice-action': []; 'notice-dismissed': [] }>()
</script>

<style scoped>
.chat {
  position: relative;
  display: grid;
  grid-template-rows: minmax(0, 1fr) auto;
  height: 100%;
  min-height: 0;
}
.chat:has(> .reply-thread) {
  grid-template-rows: minmax(0, 1fr) auto auto;
}
</style>
