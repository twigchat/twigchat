<template>
  <ChatFrame :key="previewKey(channel)" :label="`#${channel.login}`">
    <ol ref="timeline" class="timeline" aria-label="Sample messages">
      <ChatMessage
        v-for="message in messages"
        :key="`${message.time}-${message.user}`"
        v-bind="message"
        :appearance="appearance"
        @copy="copyToDraft"
      />
    </ol>
    <ChatComposer ref="composer" v-model="draft" :channel="channel.login" preview disabled />
  </ChatFrame>
</template>

<script setup lang="ts">
import { computed, inject, reactive, useTemplateRef } from 'vue'
import { previewKey, type PreviewChannel } from '../preview/channels'
import { previewMessages } from '../preview/messages'
import { useSavedChatSettings } from '../settings/chatSettings'
import { chatFiltersKey } from '../settings/chatFilters'
import ChatComposer from './ChatComposer.vue'
import ChatFrame from './ChatFrame.vue'
import ChatMessage from './ChatMessage.vue'

const props = defineProps<{ channel: PreviewChannel }>()
const appearance = useSavedChatSettings()
const filters = inject(chatFiltersKey)
const timeline = useTemplateRef('timeline')
const composer = useTemplateRef('composer')
const messages = computed(() =>
  previewMessages[props.channel.artwork].filter(
    ({ user, text }) => !filters || filters.visible.value({ senderName: user, text }),
  ),
)
const drafts = reactive<Record<string, string>>({})
const draft = computed({
  get: () => drafts[previewKey(props.channel)] ?? '',
  set: (text: string) => {
    drafts[previewKey(props.channel)] = text
  },
})

function copyToDraft(text: string) {
  draft.value = text
  if (timeline.value) timeline.value.scrollTop = timeline.value.scrollHeight
  composer.value?.focusPreviewDraft()
}
</script>

<style scoped src="./timeline.css"></style>
