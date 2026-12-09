import { computed, ref, type Ref } from 'vue'
import { matchingCommands } from './chatCommands'
import { insertDraft } from './draftDocument'
import { suggestionKey } from './suggestionKey'

export function useCommandCompletion(
  editor: Readonly<Ref<HTMLElement | null>>,
  edited: () => void,
) {
  const prefix = ref('')
  const selected = ref(0)
  const options = computed(() => matchingCommands(prefix.value))
  const labels = computed(() => options.value.map(({ description }) => description))

  function close() {
    prefix.value = ''
    selected.value = 0
  }

  function update() {
    const field = editor.value
    const selection = window.getSelection()

    if (!field || !selection?.isCollapsed || !field.contains(selection.focusNode)) return close()

    // A command prefix occupies the entire draft. Keep multiline drafts intact.
    if (field.childElementCount) return close()

    const text = field.textContent ?? ''

    if (prefix.value !== text) selected.value = 0
    prefix.value = text
  }

  function pick(label: string) {
    const option = options.value.find(({ description }) => description === label)
    const field = editor.value

    if (!field || !option || field.textContent !== prefix.value) return close()

    const range = document.createRange()
    range.selectNodeContents(field)
    close()
    insertDraft(field, range, [option.name + ' '])
    edited()
  }

  function keydown(event: KeyboardEvent) {
    const action = suggestionKey(event, selected.value, labels.value.length)

    if (typeof action === 'number') selected.value = action
    if (action === 'pick') pick(labels.value[selected.value])
    if (action === 'close') close()

    return action !== undefined
  }

  return { labels, selected, update, close, pick, keydown }
}
