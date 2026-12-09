import { onBeforeUnmount, onMounted, shallowRef, type Ref } from 'vue'
import { insertDraft, placeAfter, wordAtCaret } from './draftDocument'
import { updateEmote } from './draftArtwork'
import type { DraftEmotes } from './draft'
import type { EmoteFragment } from './messageFragment'

export function useDraftCompletion(
  editor: Readonly<Ref<HTMLElement | null>>,
  edited: (event?: Event) => void,
) {
  const cycle = shallowRef<{
    matches: EmoteFragment[]
    index: number
    token: HTMLElement
    caret: Range
  }>()
  const completedPrefixes = new WeakMap<HTMLElement, string>()
  let undoTokens: HTMLElement[] = []

  onMounted(() => document.addEventListener('selectionchange', checkCaret))
  onBeforeUnmount(() => document.removeEventListener('selectionchange', checkCaret))

  function closeSuggestions() {
    cycle.value = undefined
  }

  function checkCaret() {
    const active = cycle.value
    const selection = window.getSelection()

    if (
      active &&
      (!active.token.isConnected ||
        !selection?.isCollapsed ||
        selection.anchorNode !== active.caret.startContainer ||
        selection.anchorOffset !== active.caret.startOffset)
    )
      closeSuggestions()
  }

  function select(index: number) {
    const active = cycle.value

    if (!active) return

    updateEmote(active.token, active.matches[index])
    cycle.value = { ...active, index }
    edited()
  }

  function beforeEdit(event: InputEvent) {
    if (event.inputType === 'historyUndo' && editor.value) {
      undoTokens = Array.from(editor.value.querySelectorAll<HTMLElement>('[data-draft-emote]'))
    }
  }

  function onInput(event: Event) {
    // The rich insertion publishes once its non-editable tokens have their artwork.
    if (editor.value?.contentEditable === 'true') return

    if (event instanceof InputEvent && event.inputType === 'historyUndo') {
      const selection = window.getSelection()
      const restored = selection?.toString()

      if (
        restored &&
        undoTokens.some((token) => !token.isConnected && completedPrefixes.get(token) === restored)
      ) {
        selection?.collapseToEnd()
      }
      undoTokens = []
    }

    closeSuggestions()
    edited(event)
  }

  function complete(event: KeyboardEvent, emotes: DraftEmotes) {
    if (event.key !== 'Tab' && event.key !== ' ') return
    if (
      event.isComposing ||
      event.keyCode === 229 ||
      event.ctrlKey ||
      event.altKey ||
      event.metaKey ||
      !editor.value
    )
      return

    checkCaret()
    const active = cycle.value

    if (event.key === 'Tab' && active) {
      event.preventDefault()
      const step = event.shiftKey ? -1 : 1
      select((active.index + step + active.matches.length) % active.matches.length)
      return
    }

    if (event.shiftKey) return

    const target = wordAtCaret(editor.value)
    const exact = event.key === ' '

    if (!target) return
    if (!exact && !target.atWordEnd) return

    const matches = exact ? [] : emotes.suggest(target.word)
    const emote = exact ? emotes.find(target.word) : matches[0]

    if (!emote) return

    event.preventDefault()
    const [token] = insertDraft(editor.value, target.range, exact ? [emote, ' '] : [emote])

    if (token) {
      completedPrefixes.set(token, target.word)

      if (!exact) {
        const caret = placeAfter(token)

        if (matches.length > 1) cycle.value = { matches, index: 0, token, caret }
      }
    }
    edited()
  }

  return { cycle, select, closeSuggestions, complete, beforeEdit, onInput }
}
