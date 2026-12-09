<template>
  <ChatFrame
    :label="`Private whisper with @${thread.login}`"
    :notice="thread.error"
    :notice-key="toastContext"
    @notice-dismissed="focusDraft"
  >
    <ChatTimeline
      ref="timeline"
      :viewer-id="viewerId"
      :messages="messages"
      :reading-position="thread.readingPosition"
      :can-reply="false"
      @copy="copyToDraft"
    />
    <ComposerFrame aria-label="Whisper composer">
      <textarea
        ref="editor"
        v-model="draft"
        class="draft-field"
        rows="2"
        :aria-label="`Private message to @${thread.login}`"
        :placeholder="`Whisper @${thread.login}…`"
        @keydown.enter="sendFromKeyboard"
      />
      <template #tools
        ><span class="count" data-tooltip="Draft character count"
          >{{ length }} / {{ limit }}</span
        ></template
      >
      <template #send>
        <UiIconButton
          icon="send"
          label="Send whisper"
          data-tooltip="Enter sends.&#10;Shift+Enter adds a line."
          variant="primary"
          :disabled="disabled"
          @click="emit('send')"
        />
      </template>
    </ComposerFrame>
  </ChatFrame>
</template>

<script setup lang="ts">
import { computed, useTemplateRef } from 'vue'
import UiIconButton from '../../ui/UiIconButton.vue'
import ComposerFrame from '../chat/ComposerFrame.vue'
import ChatFrame from '../chat/ChatFrame.vue'
import ChatTimeline from '../chat/ChatTimeline.vue'
import { useChatPresentation } from '../chat/useChatPresentation'
import type { WhisperThread } from './useWhispers'

const props = defineProps<{ thread: WhisperThread; viewerId?: string }>()
const emit = defineEmits<{ send: [] }>()
const draft = defineModel<string>({ required: true })
const editor = useTemplateRef('editor')
const timeline = useTemplateRef('timeline')
const messages = useChatPresentation().track(
  () => props.thread.messages,
  () => props.thread.id,
)
const length = computed(() => [...draft.value].length)
const limit = computed(() => (props.thread.received ? 10_000 : 500))
const disabled = computed(
  () => props.thread.sending || !draft.value.trim() || length.value > limit.value,
)
const toastContext = computed(() => [props.thread.id, props.thread.sending])

function copyToDraft(text: string) {
  draft.value = text
  timeline.value?.showLatest()
  focusDraft()
}

function focusDraft() {
  editor.value?.focus({ preventScroll: true })
}

function sendFromKeyboard(event: KeyboardEvent) {
  if (event.shiftKey || event.isComposing || event.keyCode === 229) return

  event.preventDefault()
  if (!event.altKey && !event.metaKey && !event.repeat && !disabled.value) emit('send')
}

defineExpose({ focusDraft })
</script>
