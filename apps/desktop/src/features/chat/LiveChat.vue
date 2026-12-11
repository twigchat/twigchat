<template>
  <ChatFrame
    :label="`#${conversation.login}`"
    :notice="chatNotice"
    :notice-key="toastContext"
    :notice-action="
      conversation.sendingRetryAvailable
        ? 'Retry sending'
        : !kick && conversation.readOnly && access?.kind !== 'viewer'
          ? 'Sign in to send'
          : undefined
    "
    @notice-action="
      conversation.sendingRetryAvailable ? conversation.retrySending() : emit('account')
    "
    @notice-dismissed="editor?.focus()"
  >
    <ChatTimeline
      ref="timeline"
      :channel="conversation"
      :viewer-id="access?.kind === 'viewer' ? access.viewerId : undefined"
      :messages="messages"
      :reading-position="conversation.readingPosition"
      :can-reply="!restriction"
      :kick="kick"
      @copy="copyToDraft"
      @reply="setReply"
    />
    <ReplyThread
      v-if="conversation.replyParent && !restriction"
      :key="conversation.replyParent.threadId || conversation.replyParent.id"
      :parent="conversation.replyParent"
      :messages="threadMessages"
      :awaiting-echo="conversation.awaitingEcho"
      :kick="kick"
      @close="setReply()"
      @profile="timeline?.openProfile($event)"
      @mention="timeline?.openMention($event)"
    />
    <ChatComposer
      :channel="conversation.login"
      :model-value="conversation.draft"
      :disabled="command ? commandBusy || !!restriction : !conversation.canSend"
      :command="command"
      :emotes="conversation.draftEmotes"
      :picker-disabled="!!restriction"
      :prepare-send="prepareSend"
      @command="runCommand"
      @finish-picker="editor?.finishPicker($event)"
      @finish-notepad="editor?.finishNotepad($event)"
    >
      <DraftEditor
        ref="editor"
        :parts="conversation.draftParts"
        :caret="conversation.draftCaret"
        :emotes="conversation.draftEmotes"
        :restriction="restriction"
        :kick="kick"
        :suggest-mentions="(prefix) => conversation.suggestMentions(prefix, kick)"
        :recall="conversation.recallDraft"
        @edit="conversation.updateDraft"
        @remember-caret="conversation.draftCaret = $event"
      />
    </ChatComposer>
  </ChatFrame>
</template>

<script setup lang="ts">
import { computed, provide, ref, useTemplateRef } from 'vue'
import { incomingViewerMention, viewerMentionKey } from './viewerMention'
import ChatFrame from './ChatFrame.vue'
import ChatComposer from './ChatComposer.vue'
import DraftEditor from './DraftEditor.vue'
import ChatTimeline from './ChatTimeline.vue'
import type { ChannelAccess } from '../account/useTwitchAccount'
import { useChatCommands } from './useChatCommands'
import type { WhisperThread } from '../whispers/useWhispers'
import ReplyThread from './ReplyThread.vue'
import { useChatPresentation } from './useChatPresentation'
import type { Conversation, ReplyParent } from './conversation'

const props = defineProps<{
  conversation: Conversation
  access?: ChannelAccess
  resolveRecipient?: (login: string) => Promise<WhisperThread | undefined>
}>()
const emit = defineEmits<{ account: []; whisper: [id: string] }>()
const kick = computed(() => props.access?.platform === 'kick')
provide(
  viewerMentionKey,
  computed(() => incomingViewerMention(props.access)),
)
const timeline = useTemplateRef('timeline')
const presentation = useChatPresentation()
const messages = presentation.track(
  () => props.conversation.messages,
  () => [props.conversation.key, props.conversation.initialHistory],
)
const threadMessages = presentation.track(
  () => props.conversation.threadMessages,
  () => props.conversation.replyParent,
)
const editor = useTemplateRef('editor')
const {
  command,
  busy: commandBusy,
  feedback: commandNotice,
  run: runChatCommand,
} = useChatCommands(
  props,
  (id) => emit('whisper', id),
  () => editor.value?.showCommands(),
  (login) => timeline.value?.openMention(login),
)

defineExpose({ focusDraft: () => editor.value?.focus() })

const commandAttempt = ref(0)
const toastContext = computed(() => [
  props.conversation.key,
  commandAttempt.value,
  props.conversation.sending,
])
function runCommand() {
  commandAttempt.value++
  return runChatCommand()
}

function prepareSend(): ReturnType<Conversation['prepareSend']> {
  const send = props.conversation.prepareSend()

  if (!send) return

  return (mode) => {
    editor.value?.closeEmotes()
    return send(mode)
  }
}

function copyToDraft(text: string) {
  props.conversation.editDraft(text)
  props.conversation.draftCaret = text.length
  timeline.value?.showLatest()
  editor.value?.focus()
}

function setReply(parent?: ReplyParent) {
  props.conversation.setReply(parent)
  editor.value?.focus()
}

const restriction = computed(() => {
  if (props.conversation.restricted) {
    return props.conversation.notice || "You are banned from this channel's chat."
  }
})

const chatNotice = computed(() => {
  if (restriction.value) return restriction.value
  if (commandNotice.value) return commandNotice.value
  if (kick.value && props.conversation.status !== 'joined') return
  if (props.conversation.notice) return props.conversation.notice

  switch (props.conversation.status) {
    case 'not-found':
      return 'Channel not found'
    case 'unavailable':
      return "Couldn't open this chat."
    case 'unverified':
      return "Couldn't verify this Twitch channel."
    case 'paused':
      return 'Live chat paused'
  }
  if (!kick.value && props.conversation.readOnly) return 'Sign in to Twitch to send messages.'
})
</script>
