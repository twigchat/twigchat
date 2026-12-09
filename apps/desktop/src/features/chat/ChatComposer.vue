<template>
  <ComposerFrame
    :style="chatScales(settings)"
    :aria-label="preview ? 'Preview message composer' : 'Message composer'"
    @keydown="handleKey"
  >
    <slot>
      <textarea
        ref="previewDraft"
        class="draft-field"
        :value="model"
        rows="2"
        aria-label="Message draft"
        placeholder="Write a preview draft…"
        @input="model = ($event.target as HTMLTextAreaElement).value"
      />
    </slot>
    <template #tools>
      <div class="emote-tool">
        <UiIconButton
          icon="smile"
          label="Open emotes"
          :disabled="pickerDisabled"
          data-tooltip="Open emotes"
          @click="popup = 'emotes'"
        />
        <span v-show="characterCount" class="draft-count" data-tooltip="Draft character count">
          {{ characterCount }}
        </span>
      </div>
      <UiIconButton
        class="notepad"
        variant="secondary"
        icon="notepad"
        label="Open notepad"
        :disabled="pickerDisabled"
        data-tooltip="Open notepad"
        @click="popup = 'notepad'"
      />
    </template>
    <template #send>
      <UiIconButton
        icon="send"
        class="send"
        variant="primary"
        label="Send message"
        :disabled="disabled && !holding"
        :data-tooltip="
          preview
            ? 'Preview chat is read-only'
            : 'Send message\nCtrl+Enter or holding down the button spams the message instead'
        "
        @keydown.enter="$event.repeat && $event.preventDefault()"
        @pointerdown="!command && pointerDown($event)"
        @click="command ? emit('command') : click($event)"
      />
    </template>
  </ComposerFrame>

  <NotepadDialog
    v-if="popup === 'notepad'"
    :draft="model"
    @close="finishNotepad()"
    @insert="finishNotepad"
  />
  <EmotePicker
    v-if="popup === 'emotes'"
    :catalogue="groups"
    @close="finishPicker()"
    @pick="finishPicker"
  />
</template>

<script setup lang="ts">
import { computed, nextTick, onDeactivated, ref, useTemplateRef, watch } from 'vue'
import okayeg from '../../assets/okayeg.png'
import ComposerFrame from './ComposerFrame.vue'
import EmotePicker from './EmotePicker.vue'
import type { DraftEmotes, EmoteGroup } from './draft'
import UiIconButton from '../../ui/UiIconButton.vue'
import NotepadDialog from './NotepadDialog.vue'
import { useHoldToSend } from './useHoldToSend'
import type { Conversation } from './conversation'
import { chatScales, useSavedChatSettings } from '../settings/chatSettings'

const props = defineProps<{
  channel: string
  preview?: boolean
  emotes?: DraftEmotes
  pickerDisabled?: boolean
  disabled: boolean
  prepareSend?: Conversation['prepareSend']
  command?: boolean
}>()
const model = defineModel<string>({ required: true })
const previewDraft = useTemplateRef('previewDraft')
defineExpose({ focusPreviewDraft: () => previewDraft.value?.focus({ preventScroll: true }) })
const characterCount = computed(() => Array.from(model.value).length)
const emit = defineEmits<{
  command: []
  finishPicker: [name?: string]
  finishNotepad: [text?: string]
}>()
const groups = computed<EmoteGroup[]>(
  () =>
    props.emotes?.browse() ?? [
      {
        provider: '7TV',
        emotes: [{ kind: 'emote', text: 'okayeg', src: okayeg }],
      },
    ],
)
const popup = ref<'notepad' | 'emotes' | null>(null)
const settings = useSavedChatSettings()
const { holding, pointerDown, keyDown, click, cancel } = useHoldToSend(
  () => props.prepareSend?.(),
  () => settings.value.repeatIntervalMs,
)

onDeactivated(closePopup)
watch(() => props.channel, closePopup)
watch(() => props.command, cancel)

function handleKey(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return

  const inDraft =
    event.target instanceof HTMLElement && event.target.matches('[contenteditable], textarea')
  if (
    inDraft &&
    event.key === 'Tab' &&
    !event.shiftKey &&
    !event.ctrlKey &&
    !event.altKey &&
    !event.metaKey
  ) {
    event.preventDefault()
    return
  }
  if (inDraft && event.key === 'Enter' && !event.ctrlKey && !event.shiftKey) {
    event.preventDefault()
    if (!event.repeat && !event.altKey && !event.metaKey && !props.disabled) {
      if (props.command) emit('command')
      else void props.prepareSend?.()?.('once')
    }
    return
  }
  if (!props.command) return keyDown(event)
  if (!event.ctrlKey || event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return

  event.preventDefault()
  event.stopPropagation()
  if (!event.repeat && !props.disabled) emit('command')
}

function closePopup() {
  cancel()
  popup.value = null
}

async function finishNotepad(text?: string) {
  popup.value = null

  if (props.preview) {
    if (text !== undefined) model.value = text
    return
  }

  await nextTick()
  emit('finishNotepad', text)
}

async function finishPicker(name?: string) {
  popup.value = null
  await nextTick()

  if (props.preview) {
    if (name) model.value += model.value && !model.value.endsWith(' ') ? ' ' + name : name
  } else {
    emit('finishPicker', name)
  }
}
</script>

<style scoped>
.emote-tool {
  flex: 0 0 58%;
}
.draft-count {
  position: absolute;
  inset-block-start: 0;
  inset-inline-start: var(--draft-count-inset);
  background: var(--color-field);
  color: var(--color-text-muted);
  font-size: var(--text-draft-count);
  line-height: 0.8;
  font-variant-numeric: tabular-nums;
}
</style>
