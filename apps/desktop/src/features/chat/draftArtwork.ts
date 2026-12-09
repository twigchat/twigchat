import { emoteTooltip } from './emoteTooltip'
import { loadEmoteImage, sameEmoteArtwork } from './emoteImage'
import type { EmoteFragment } from './messageFragment'

const artwork = new WeakMap<HTMLElement, EmoteFragment>()
const loadedSources = new Map<string, string>()

export function sentDraftArtwork(emote: EmoteFragment) {
  const cachedSrc = loadedSources.get(emote.src)
  return cachedSrc ? { ...emote, cachedSrc } : emote
}

export function updateEmote(token: HTMLElement, emote: EmoteFragment) {
  const image = document.createElement('img')
  image.className = 'chat-inline-emote'
  image.alt = emote.text
  image.dataset.tooltip = emoteTooltip(emote)
  image.draggable = false

  if (emote.width) image.width = emote.width
  if (emote.height) image.height = emote.height

  if (emote.srcset) {
    image.addEventListener('load', () => {
      if (!image.naturalWidth || !image.currentSrc) return

      loadedSources.delete(emote.src)
      loadedSources.set(emote.src, image.currentSrc)
      if (loadedSources.size > 256) loadedSources.delete(loadedSources.keys().next().value!)
    })
  }
  loadEmoteImage(image, emote, () => image.replaceWith(emote.text))
  token.contentEditable = 'false'
  token.dataset.draftEmote = emote.text
  token.replaceChildren(image)
  artwork.set(token, emote)
}

export function emoteToken(name: string) {
  const token = document.createElement('span')
  token.contentEditable = 'false'
  token.dataset.draftEmote = name
  token.textContent = name

  return token
}

export function committedName(token: HTMLElement) {
  const name = token.dataset.draftEmote

  if (token.contentEditable === 'false' || token.textContent === name) return name

  // Editing the literal spelling turns it into ordinary draft text.
  delete token.dataset.draftEmote
}

export function refreshDraftEmote(
  token: HTMLElement,
  name: string,
  emote: EmoteFragment | undefined,
  selection: Selection | null,
  savedRange?: Range,
) {
  if (!emote) {
    artwork.delete(token)
    if (token.contentEditable === 'false') token.removeAttribute('contenteditable')
    if (token.textContent !== name) token.textContent = name
    return false
  }

  if (sameEmoteArtwork(emote, artwork.get(token))) return false

  // The picker can own focus while its draft selection still ends inside an editable name.
  if (
    !selection &&
    savedRange &&
    token.contentEditable !== 'false' &&
    (token.contains(savedRange.startContainer) || token.contains(savedRange.endContainer))
  )
    return true

  if (
    selection &&
    token.contentEditable !== 'false' &&
    (token.contains(selection.focusNode) || token.contains(selection.anchorNode))
  ) {
    const node = selection.focusNode
    const offset = selection.focusOffset

    if (!selection.isCollapsed || (node instanceof Text && offset > 0 && offset < node.length))
      return true

    const edge = document.createRange()
    edge.selectNode(token)
    edge.collapse(offset === 0)
    selection.collapse(edge.startContainer, edge.startOffset)
  }
  updateEmote(token, emote)
  return false
}
