<template>
  <section class="reply-thread" aria-label="Reply thread">
    <header>
      <span>Replying to {{ parent.senderName }}</span>
      <UiIconButton
        compact
        variant="quiet"
        icon="close"
        label="Close reply thread"
        @click="emit('close')"
      />
    </header>
    <div ref="list" class="thread-scroll" data-stable-hover @scroll="rememberScroll" tabindex="0">
      <ol ref="content" aria-label="Thread messages">
        <ChatMessage
          v-for="line in messages"
          :key="line.id"
          v-memo="[line, appearance]"
          v-bind="chatMessageProps(line)"
          :appearance="appearance"
          :kick="kick"
          :awaiting-echo="awaitingEcho(line.id)"
          interactive
          hide-actions
          @profile="emit('profile', $event ?? line)"
          @mention="emit('mention', $event)"
        />
      </ol>
    </div>
  </section>
</template>

<script setup lang="ts">
import { onMounted, onBeforeUnmount, useTemplateRef, watch } from 'vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import { useSavedChatSettings } from '../settings/chatSettings'
import ChatMessage from './ChatMessage.vue'
import { chatMessageProps } from './chatMessageProps'
import type { Chatter, ChatLine, ReplyParent } from './conversation'

const props = defineProps<{
  parent: ReplyParent
  messages: readonly ChatLine[]
  awaitingEcho: (id: string) => boolean
  kick?: boolean
}>()
const emit = defineEmits<{ close: []; profile: [user: Chatter]; mention: [login: string] }>()
const appearance = useSavedChatSettings()
const list = useTemplateRef('list')
const content = useTemplateRef('content')
let following = true
let observer: ResizeObserver | undefined

function rememberScroll() {
  const el = list.value
  if (el) following = el.scrollHeight - el.clientHeight - el.scrollTop <= 1
}
function follow() {
  if (following && list.value) list.value.scrollTop = list.value.scrollHeight
}

watch(() => props.messages, follow, { flush: 'post' })
onMounted(() => {
  if (content.value && typeof ResizeObserver !== 'undefined') {
    observer = new ResizeObserver(follow)
    observer.observe(content.value)
    if (list.value) observer.observe(list.value)
  }
  follow()
})
onBeforeUnmount(() => observer?.disconnect())
</script>

<style scoped>
.reply-thread {
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  max-height: var(--chat-thread-max-height);
  min-height: 0;
  border-top: 1px solid var(--color-divider);
  background: var(--color-panel);
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-inline: var(--space-2);
  color: var(--color-text-muted);
  font-size: var(--text-small);
}
.thread-scroll {
  overflow-y: auto;
  overscroll-behavior: contain;
}
ol {
  margin: 0;
  padding: 0 var(--space-1);
  list-style: none;
}
</style>
