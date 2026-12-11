<template>
  <EmoteSuggestions
    v-if="cycle"
    :id="listId"
    :matches="cycle.matches"
    :selected="cycle.index"
    @select="select"
  />
  <DraftSuggestions
    v-else-if="mentions.length"
    :id="listId"
    :matches="mentions"
    label="Recent chatters"
    :selected="mentionIndex"
    @select="mention.pick"
    v-slot="{ option }"
    >@{{ option }}</DraftSuggestions
  >
  <DraftSuggestions
    v-else-if="commandLabels.length"
    :id="listId"
    label="Chat commands"
    :matches="commandLabels"
    :selected="commandIndex"
    @select="commands.pick"
  />
  <div
    ref="editor"
    class="draft-field"
    :class="{ 'draft-empty': !restriction && !parts.length }"
    role="textbox"
    aria-label="Message draft"
    aria-multiline="true"
    :aria-readonly="!!restriction"
    aria-autocomplete="list"
    :aria-controls="activeOption !== undefined ? listId : undefined"
    :aria-activedescendant="activeOption !== undefined ? listId + '-' + activeOption : undefined"
    :contenteditable="restriction ? 'false' : 'plaintext-only'"
    tabindex="0"
    aria-placeholder="Write a message…"
    @input="input"
    @beforeinput="beforeInput"
    @focus="restoreCaret"
    @blur="rememberCaret"
    @pointerdown="closeSuggestions"
    @compositionstart="closeSuggestions"
    @compositionend="finishComposition"
    @keydown="keydown"
    @paste="paste"
    @copy="copy"
  />
</template>

<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, useId, useTemplateRef, watch } from 'vue'
import {
  insertDraft,
  followsEmote,
  insertPickedEmote,
  isOnDraftEdgeLine,
  placeAfter,
  placeAtTextOffset,
  readDraft,
  reconcileDraft,
  textAround,
  textBefore,
  writeDraft,
} from './draftDocument'
import { draftText, resolveDraftText, type DraftEmotes, type DraftPart } from './draft'
import { useDraftCompletion } from './useDraftCompletion'
import { useMentionCompletion } from './useMentionCompletion'
import { notepadKey } from './notepad'
import { notepadExpansion } from './notepadExpansion'
import EmoteSuggestions from './EmoteSuggestions.vue'
import DraftSuggestions from './DraftSuggestions.vue'
import { useCommandCompletion } from './useCommandCompletion'

const props = defineProps<{
  parts: readonly DraftPart[]
  caret?: number
  emotes: DraftEmotes
  suggestMentions: (prefix: string) => string[]
  recall?: (step: -1 | 1, atFirstLine: boolean) => boolean
  restriction?: string
  kick?: boolean
}>()
const emit = defineEmits<{ edit: [parts: DraftPart[]]; rememberCaret: [offset: number] }>()
const editor = useTemplateRef('editor')
const listId = useId()
const notepad = inject(notepadKey, undefined)
const {
  cycle,
  select,
  closeSuggestions: closeEmotes,
  complete,
  beforeEdit,
  onInput,
} = useDraftCompletion(editor, edited)
const mention = useMentionCompletion(
  editor,
  (prefix) => props.suggestMentions(prefix),
  edited,
  () => !!props.kick,
)
const { matches: mentions, selected: mentionIndex } = mention
const commands = useCommandCompletion(editor, edited)
const { labels: commandLabels, selected: commandIndex } = commands
const activeOption = computed(() => {
  if (cycle.value) return cycle.value.index
  if (mentions.value.length) return mentionIndex.value
  if (commandLabels.value.length) return commandIndex.value
})
let lastEdit: DraftPart[] | undefined
let restoreOnFocus = true
let showingRestriction = false
let waitingForCaret = false
let pasting = false
let savedSelection: { range: Range; backward: boolean } | undefined

onMounted(() => {
  sync()
  document.addEventListener('selectionchange', finishPendingArtwork)
})
onBeforeUnmount(() => {
  rememberCaret()
  document.removeEventListener('selectionchange', finishPendingArtwork)
})
watch(() => [props.parts, props.restriction], sync)
watch(
  () => props.emotes,
  () => {
    closeEmotes()

    refreshArtwork()
  },
)
defineExpose({
  focus: () => editor.value?.focus({ preventScroll: true }),
  closeEmotes,
  showCommands() {
    editor.value?.focus({ preventScroll: true })
    commands.update()
  },
  finishPicker,
  finishNotepad,
})

function closeSuggestions() {
  closeEmotes()
  mention.close()
  commands.close()
}

function restoreSelection() {
  const field = editor.value
  const selection = window.getSelection()

  if (!field?.isConnected || props.restriction || !selection) return

  field.focus({ preventScroll: true })

  if (savedSelection && field.contains(savedSelection.range.commonAncestorContainer)) {
    const { range, backward } = savedSelection
    selection.removeAllRanges()
    selection.addRange(range)

    if (backward)
      selection.setBaseAndExtent(
        range.endContainer,
        range.endOffset,
        range.startContainer,
        range.startOffset,
      )
  } else {
    placeAtTextOffset(field, props.caret ?? draftText(props.parts).length)
  }

  if (selection.rangeCount) return { field, range: selection.getRangeAt(0) }
}

function finishPicker(name?: string) {
  const target = restoreSelection()

  if (!target || !name) return

  const emote = props.emotes.find(name)

  if (emote) {
    insertPickedEmote(target.field, target.range, emote)
    edited()
  } else {
    insertText(target.field, target.range, name)
  }
}

function finishNotepad(text?: string) {
  const target = restoreSelection()

  if (target && text !== undefined) insertText(target.field, target.range, text)
}

function expandCommand(space: boolean) {
  const field = editor.value

  if (!field || !notepad?.loaded.value) return false

  const match = notepadExpansion(field, notepad.notes.value, space)

  if (!match) return false

  closeSuggestions()
  insertText(field, match.range, match.text)
  return true
}

function input(event: Event) {
  const typing =
    !props.restriction &&
    !pasting &&
    editor.value?.contentEditable === 'plaintext-only' &&
    event instanceof InputEvent &&
    !event.isComposing

  if (
    typing &&
    event.inputType === 'insertText' &&
    /^[A-Za-z0-9_]$/.test(event.data ?? '') &&
    expandCommand(false)
  )
    return

  onInput(event)
  if (!props.kick && !props.restriction && !(event as InputEvent).isComposing) commands.update()
  else commands.close()

  if (
    typing &&
    ['insertText', 'deleteContentBackward', 'deleteContentForward'].includes(event.inputType)
  )
    mention.update()
  else mention.close()
}

function beforeInput(event: InputEvent) {
  beforeEdit(event)
  const selection = window.getSelection()

  if (
    event.inputType === 'insertText' &&
    event.cancelable &&
    !event.isComposing &&
    event.data &&
    /^\S/u.test(event.data) &&
    selection?.isCollapsed &&
    selection.anchorNode &&
    followsEmote(selection.anchorNode, selection.anchorOffset)
  ) {
    event.preventDefault()
    document.execCommand('insertText', false, ' ' + event.data)
  }
}

function finishComposition() {
  const text = window.getSelection()?.focusNode

  if (text instanceof Text && /^\S/u.test(text.data) && followsEmote(text, 0))
    text.insertData(0, ' ')

  edited()
}

function keydown(event: KeyboardEvent) {
  if (props.restriction) return
  if (event.ctrlKey && event.shiftKey && (event.key === 'Control' || event.key === 'Shift'))
    closeEmotes()
  if (commands.keydown(event) || mention.keydown(event)) return

  if (
    (event.key === 'ArrowUp' || event.key === 'ArrowDown') &&
    !event.isComposing &&
    event.keyCode !== 229 &&
    !event.ctrlKey &&
    !event.metaKey &&
    !event.altKey &&
    !event.shiftKey
  ) {
    const field = editor.value
    const step = event.key === 'ArrowUp' ? -1 : 1

    if (props.recall?.(step, step === -1 && !!field && isOnDraftEdgeLine(field, step))) {
      event.preventDefault()
      return
    }

    if (step === 1 && field && props.parts.length && isOnDraftEdgeLine(field, step)) {
      event.preventDefault()
      if (!event.repeat) {
        closeSuggestions()
        window.getSelection()?.selectAllChildren(field)
        document.execCommand('delete')
      }
      return
    }
  }

  if (
    event.key === ' ' &&
    !event.isComposing &&
    event.keyCode !== 229 &&
    !event.ctrlKey &&
    !event.metaKey &&
    !event.altKey &&
    !event.shiftKey &&
    expandCommand(true)
  ) {
    event.preventDefault()
    return
  }

  complete(event, props.emotes)
}

function refreshArtwork() {
  if (!editor.value) return []

  const draft = reconcileDraft(editor.value, props.emotes, savedSelection?.range)
  waitingForCaret = draft.waitingForCaret

  return draft.parts
}

function finishPendingArtwork() {
  if (waitingForCaret) refreshArtwork()
}

function rememberCaret() {
  closeSuggestions()
  const field = editor.value
  const selection = window.getSelection()

  const node = selection?.focusNode

  if (showingRestriction || !field || !node || !field.contains(node)) return

  if (selection.rangeCount && field.contains(selection.anchorNode)) {
    savedSelection = {
      range: selection.getRangeAt(0).cloneRange(),
      backward: selection.direction === 'backward',
    }
  }

  emit('rememberCaret', textBefore(field, node, selection.focusOffset).length)
}

function restoreCaret() {
  if (restoreOnFocus && editor.value && props.caret !== undefined && !props.restriction)
    placeAtTextOffset(editor.value, props.caret)
  restoreOnFocus = false
}

function sync() {
  if (!editor.value) return

  if (props.restriction) {
    rememberCaret()
    showingRestriction = true
    restoreOnFocus = true
    writeDraft(editor.value, props.parts, props.emotes)
    lastEdit = undefined
  } else if (lastEdit !== props.parts) {
    closeSuggestions()
    savedSelection = undefined
    lastEdit = undefined
    writeDraft(editor.value, props.parts, props.emotes)

    if (editor.value === document.activeElement) {
      if (showingRestriction) restoreCaret()
      else if (props.caret !== undefined) placeAtTextOffset(editor.value, props.caret)
    }
    showingRestriction = false
  }
}

function edited(event?: Event) {
  if (!editor.value || props.restriction) return

  lastEdit =
    event instanceof InputEvent && event.isComposing ? readDraft(editor.value) : refreshArtwork()
  emit('edit', lastEdit)
}

function copy(event: ClipboardEvent) {
  const selection = window.getSelection()

  if (!event.clipboardData || !editor.value || !selection?.rangeCount || selection.isCollapsed)
    return

  const parts = readDraft(editor.value, selection.getRangeAt(0))
  event.clipboardData.setData('text/plain', draftText(parts))
  event.preventDefault()
}

function paste(event: ClipboardEvent) {
  const field = editor.value
  const selection = window.getSelection()

  if (!event.clipboardData || props.restriction || !field || !selection?.rangeCount) return

  closeSuggestions()
  event.preventDefault()
  const text = event.clipboardData.getData('text/plain').replace(/\r\n?/g, '\n')

  if (!text) return

  insertText(field, selection.getRangeAt(0), text, true)
}

function insertText(field: HTMLElement, range: Range, text: string, fromClipboard = false) {
  if (range.collapsed && /^\S/u.test(text) && followsEmote(range.startContainer, range.startOffset))
    text = ' ' + text

  const { before, after } = textAround(field, range)
  const parts = resolveDraftText(text, props.emotes, before, after)

  if (fromClipboard && parts.every((part) => typeof part === 'string')) {
    pasting = true
    try {
      document.execCommand('insertText', false, text)
    } finally {
      pasting = false
    }
    return
  }

  const tokens = insertDraft(field, range, parts, after)
  const last = tokens.at(-1)

  if (last && typeof parts.at(-1) !== 'string') placeAfter(last)
  edited()
}
</script>

<style scoped>
.draft-field {
  position: relative;
  height: 100%;
  line-height: var(--composer-line-height);
  overflow-y: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.draft-field :deep(.chat-inline-emote) {
  vertical-align: middle;
}

.draft-empty::before {
  content: attr(aria-placeholder);
  position: absolute;
  inset-block-start: var(--space-1);
  inset-inline: var(--space-1);
  color: var(--color-quiet);
  pointer-events: none;
}
</style>
