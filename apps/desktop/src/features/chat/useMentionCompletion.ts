import { computed, onBeforeUnmount, onMounted, ref, shallowRef, type Ref } from 'vue'
import { insertDraft, textAround } from './draftDocument'
import { draftTrigger } from './draftTrigger'
import { mentionSyntax } from './mentionSyntax'
import { suggestionKey } from './suggestionKey'

export function useMentionCompletion(
  editor: Readonly<Ref<HTMLElement | null>>,
  suggest: (prefix: string) => string[],
  edited: () => void,
  kick: () => boolean,
) {
  const target = shallowRef<ReturnType<typeof draftTrigger>>()
  const choice = ref<string>()
  const matches = computed(() => (target.value ? suggest(target.value.name) : []))
  const selected = computed(() => Math.max(0, matches.value.indexOf(choice.value ?? '')))

  function close() {
    target.value = undefined
    choice.value = undefined
  }

  function update() {
    target.value = editor.value
      ? draftTrigger(editor.value, '@', mentionSyntax(kick()).beforeCaret)
      : undefined
    choice.value = undefined
  }

  function checkCaret() {
    if (!target.value || !editor.value) return

    const current = draftTrigger(editor.value, '@', mentionSyntax(kick()).beforeCaret)

    if (
      !current ||
      current.name !== target.value.name ||
      current.range.compareBoundaryPoints(Range.END_TO_END, target.value.range) !== 0
    )
      close()
  }

  function pick(login: string) {
    checkCaret()
    const field = editor.value
    const range = target.value?.range.cloneRange()

    if (!field || !range || !matches.value.includes(login)) return

    // Replace the entire login when the viewer completes from the middle of a name.
    let node: Node | null = range.endContainer
    let offset = range.endOffset
    let space = false
    while (node instanceof Text) {
      const tail = node.data.slice(offset)
      const suffix = tail.match(mentionSyntax(kick()).afterCaret)![0]
      space = tail[suffix.length] === ' '
      range.setEnd(node, offset + suffix.length + Number(space))
      if (suffix.length < tail.length) break

      node = node.nextSibling
      offset = 0
    }

    const { after } = textAround(field, range)
    close()
    insertDraft(field, range, ['@' + login + (space || !after ? ' ' : '')], after)
    edited()
  }

  function keydown(event: KeyboardEvent) {
    checkCaret()
    const options = matches.value
    const action = suggestionKey(event, selected.value, options.length)

    if (typeof action === 'number') choice.value = options[action]
    if (action === 'pick') pick(options[selected.value])
    if (action === 'close') close()

    return action !== undefined
  }

  onMounted(() => document.addEventListener('selectionchange', checkCaret))
  onBeforeUnmount(() => document.removeEventListener('selectionchange', checkCaret))

  return { matches, selected, update, close, pick, keydown }
}
