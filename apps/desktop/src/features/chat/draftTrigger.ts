import { mentionSyntax } from './mentionSyntax'

// Undo can split a typed name across adjacent text nodes.
export function draftTrigger(
  field: HTMLElement,
  trigger: '@' | '!',
  nameBeforeCaret = mentionSyntax().beforeCaret,
) {
  const selection = window.getSelection()

  if (!selection?.rangeCount || !selection.isCollapsed || !field.contains(selection.anchorNode))
    return

  const range = selection.getRangeAt(0).cloneRange()
  const end = range.endContainer
  let node = end instanceof Text ? end : end.childNodes[range.endOffset - 1]

  if (!(node instanceof Text) || node.parentElement?.closest('[data-draft-emote]')) return

  let offset = node === end ? range.endOffset : node.length
  let name = ''
  range.setEnd(node, offset)

  while (node instanceof Text) {
    const prefix = node.data.slice(0, offset)
    const tail = prefix.match(nameBeforeCaret)![0]
    name = tail + name
    const start = offset - tail.length

    if (prefix[start - 1] === trigger) {
      range.setStart(node, start - 1)
      return { range, name }
    }

    if (start || !(node.previousSibling instanceof Text)) return

    offset = node.previousSibling.length
    node = node.previousSibling
  }
}
