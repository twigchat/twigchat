import { draftText, type DraftEmotes, type DraftPart, type ResolvedDraftPart } from './draft'
import type { EmoteFragment } from './messageFragment'

import { committedName, emoteToken, refreshDraftEmote, updateEmote } from './draftArtwork'

function isWholeDraftWord(parts: readonly DraftPart[], index: number) {
  const before = parts[index - 1]
  const after = parts[index + 1]

  return (
    (!before || (typeof before === 'string' && /\s$/u.test(before))) &&
    (!after || (typeof after === 'string' && /^\s/u.test(after)))
  )
}

export function writeDraft(editor: HTMLElement, parts: readonly DraftPart[], emotes: DraftEmotes) {
  editor.replaceChildren(
    ...parts.map((part, index) => {
      if (typeof part === 'string') return part

      const token = emoteToken(part.text)
      const emote = isWholeDraftWord(parts, index) ? emotes.find(part.text) : undefined

      if (emote) updateEmote(token, emote)
      else token.removeAttribute('contenteditable')

      return token
    }),
  )

  // Chromium keeps a separate display newline at the end of a plaintext editing host.
  if (editor.lastChild?.textContent?.endsWith('\n')) editor.append('\n')
}

export function readDraft(
  editor: HTMLElement,
  range?: Range,
  tokens?: Map<number, { node: HTMLElement; name: string }>,
): DraftPart[] {
  const parts: DraftPart[] = []

  function read(parent: Node) {
    let last = parent.lastChild

    while (last instanceof Text && !last.data) last = last.previousSibling

    for (const child of parent.childNodes) {
      if (range && !range.intersectsNode(child)) continue

      if (child instanceof Text) {
        if (!child.data || (child.data === '\n' && child === last)) continue

        const start = range?.startContainer === child ? range.startOffset : 0
        const end = range?.endContainer === child ? range.endOffset : child.length
        parts.push(child.data.slice(start, end))
      } else if (child instanceof HTMLElement && child.dataset.draftEmote) {
        const name = committedName(child)

        if (name && (child.contentEditable === 'false' || !range)) {
          tokens?.set(parts.length, { node: child, name })
          parts.push({ text: name })
        } else {
          read(child)
        }
      } else if (child instanceof HTMLBRElement) {
        if (child.nextSibling) parts.push('\n')
      } else {
        // Pasting multiple lines can produce one div per line.
        if (
          child.nodeName === 'DIV' &&
          child.previousSibling &&
          (!range ||
            (range.comparePoint(child, 0) === 0 && range.intersectsNode(child.previousSibling)))
        )
          parts.push('\n')
        read(child)
      }
    }
  }

  read(editor)

  return parts
}

export function reconcileDraft(editor: HTMLElement, emotes: DraftEmotes, savedRange?: Range) {
  const tokens = new Map<number, { node: HTMLElement; name: string }>()
  const parts = readDraft(editor, undefined, tokens)
  const selection = document.activeElement === editor ? window.getSelection() : null
  let waitingForCaret = false

  for (const [index, { node, name }] of tokens) {
    const emote = isWholeDraftWord(parts, index) ? emotes.find(name) : undefined

    if (refreshDraftEmote(node, name, emote, selection, savedRange)) waitingForCaret = true
  }

  return { parts, waitingForCaret }
}

export function textBefore(editor: HTMLElement, node: Node, offset: number) {
  const before = document.createRange()
  before.selectNodeContents(editor)
  before.setEnd(node, offset)

  return draftText(readDraft(editor, before))
}

export function isOnDraftEdgeLine(editor: HTMLElement, step: -1 | 1) {
  const selection = window.getSelection()
  if (!selection?.isCollapsed || !selection.rangeCount || !editor.contains(selection.anchorNode))
    return false

  const caret = selection.getRangeAt(0)
  const toEdge = caret.cloneRange()
  if (step === -1) toEdge.setStart(editor, 0)
  else toEdge.setEnd(editor, editor.childNodes.length)
  if (draftText(readDraft(editor, toEdge)).includes('\n')) return false

  // Soft wraps have no newline in the draft. Compare the rendered lines instead.
  const rects = toEdge.getClientRects()
  const last = rects.length - 1
  const edge = rects[step === -1 ? 0 : last]
  const current = caret.getClientRects()[0] ?? rects[step === -1 ? last : 0]
  return !edge || !current || (current.top < edge.bottom && current.bottom > edge.top)
}

export function textAround(editor: HTMLElement, range: Range) {
  const after = document.createRange()
  after.selectNodeContents(editor)
  after.setStart(range.endContainer, range.endOffset)

  return {
    before: textBefore(editor, range.startContainer, range.startOffset),
    after: draftText(readDraft(editor, after)),
  }
}

export function insertPickedEmote(editor: HTMLElement, range: Range, emote: EmoteFragment) {
  const { before, after } = textAround(editor, range)
  const parts: ResolvedDraftPart[] = [emote]

  if (/\S$/u.test(before)) parts.unshift(' ')
  if (/^\S/u.test(after)) parts.push(' ')

  const [token] = insertDraft(editor, range, parts, after)

  if (token) placeAfter(token)
}

export function placeAfter(token: HTMLElement) {
  const caret = document.createRange()
  caret.setStartAfter(token)
  caret.collapse(true)
  window.getSelection()?.collapse(caret.startContainer, caret.startOffset)

  return caret
}

export function followsEmote(container: Node, offset: number) {
  if (container instanceof Text && offset > 0) return false

  let previous: Node | null =
    container instanceof Text
      ? container.previousSibling
      : (container.childNodes[offset - 1] ?? null)
  while (previous instanceof Text && !previous.length) previous = previous.previousSibling

  return (
    previous instanceof HTMLElement &&
    previous.contentEditable === 'false' &&
    !!previous.dataset.draftEmote
  )
}

// A remounted editor has one direct child for each text run or committed name.
export function placeAtTextOffset(editor: HTMLElement, offset: number) {
  const selection = window.getSelection()

  for (const child of editor.childNodes) {
    const size =
      child instanceof HTMLElement
        ? (child.dataset.draftEmote?.length ?? 0)
        : (child.textContent?.length ?? 0)

    if (offset <= size) {
      if (child instanceof Text) selection?.collapse(child, offset)
      else if (
        child instanceof HTMLElement &&
        child.contentEditable !== 'false' &&
        child.firstChild instanceof Text
      )
        selection?.collapse(child.firstChild, offset)
      else {
        const caret = document.createRange()
        caret.selectNode(child)
        caret.collapse(offset === 0)
        selection?.collapse(caret.startContainer, caret.startOffset)
      }

      return
    }
    offset -= size
  }
  selection?.collapse(editor, editor.childNodes.length)
}

export function wordAtCaret(editor: HTMLElement) {
  const selection = window.getSelection()

  if (!selection?.isCollapsed || !selection.rangeCount || !editor.contains(selection.anchorNode))
    return

  const range = selection.getRangeAt(0).cloneRange()
  const { startContainer, startOffset } = range
  let node =
    startContainer instanceof Text ? startContainer : startContainer.childNodes[startOffset - 1]

  if (!(node instanceof Text) || node.parentElement?.dataset.draftEmote) return

  let offset = node === startContainer ? startOffset : node.length
  let next = node.nextSibling

  while (next instanceof Text && !next.data) next = next.nextSibling

  const following =
    node.data.slice(offset) ||
    (next instanceof HTMLDivElement || next instanceof HTMLBRElement ? '\n' : '') ||
    (next instanceof HTMLElement && next.dataset.draftEmote) ||
    next?.textContent ||
    ''

  let word = ''

  while (node instanceof Text) {
    const prefix = node.data.slice(0, offset)
    const tail = prefix.match(/\S+$/u)?.[0] ?? ''
    word = tail + word
    range.setStart(node, offset - tail.length)

    if (
      tail.length === offset &&
      node.previousSibling instanceof HTMLElement &&
      node.previousSibling.dataset.draftEmote
    )
      return
    if (tail.length < offset || !(node.previousSibling instanceof Text)) break

    offset = node.previousSibling.length
    node = node.previousSibling
  }

  if (word) return { word, range, atWordEnd: !following || /^\s/u.test(following) }
}

export function insertDraft(
  editor: HTMLElement,
  range: Range,
  parts: readonly ResolvedDraftPart[],
  followingText = '',
) {
  const fragment = document.createElement('div')
  const emotes = new Map<string, EmoteFragment>()

  for (const part of parts) {
    if (typeof part === 'string') {
      fragment.append(part)
    } else {
      emotes.set(part.text, part)
      const token = emoteToken(part.text)
      token.dataset.inserted = ''
      fragment.append(token)
    }
  }

  const tail = parts.at(-1)

  // The final line needs a display break so Select All can reach the actual trailing newline.
  if (!followingText && typeof tail === 'string' && tail.endsWith('\n'))
    fragment.append(document.createElement('br'))

  const selection = window.getSelection()

  if (selection && (!selection.rangeCount || selection.getRangeAt(0) !== range)) {
    selection.removeAllRanges()
    selection.addRange(range)
  }

  // Only this DOM-built fragment uses rich insertion. The native command records one undo step.
  editor.contentEditable = 'true'
  try {
    document.execCommand('insertHTML', false, fragment.innerHTML)
  } finally {
    editor.contentEditable = 'plaintext-only'
  }

  const inserted = Array.from(editor.querySelectorAll<HTMLElement>('[data-inserted]'))

  for (const token of inserted) {
    delete token.dataset.inserted
    const emote = emotes.get(token.dataset.draftEmote ?? '')

    if (emote) updateEmote(token, emote)
  }

  return inserted
}
