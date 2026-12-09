export interface EmoteFragment {
  kind: 'emote'
  source?: 'catalogue'
  text: string
  src: string
  srcset?: string
  previewSrc?: string
  fallbackSrc?: string
  cachedSrc?: string
  kickEmoteId?: string
  hidden?: boolean
  zeroWidth?: boolean
  width?: number
  height?: number
}

export type EmoteArtwork = Omit<EmoteFragment, 'kind' | 'text' | 'source'>

// Only ordinary text is eligible for channel emote matching. Typed Twitch fragments stay literal.
export type MessageFragment =
  | { kind: 'text' | 'literal'; text: string }
  | { kind: 'gif'; text: string; src: string }
  | EmoteFragment

export interface EmoteStack {
  kind: 'stack'
  text: string
  layers: EmoteFragment[]
}

export function groupEmotes(fragments?: readonly MessageFragment[]) {
  if (!fragments?.some((part) => part.kind === 'emote' && part.zeroWidth)) return fragments

  const display: (MessageFragment | EmoteStack)[] = []

  for (let i = 0; i < fragments.length; i++) {
    const base = fragments[i]

    if (base.kind !== 'emote') {
      display.push(base)
      continue
    }

    if (base.zeroWidth) {
      display.push({ kind: 'text', text: base.text })
      continue
    }

    const start = i
    const layers = [base]

    for (let next = start + 1; next < fragments.length; next++) {
      const part = fragments[next]

      if (part.kind === 'text' && /^[^\S\r\n]*$/u.test(part.text)) continue
      if (part.kind !== 'emote' || !part.zeroWidth) break

      layers.push(part)
      i = next
    }

    if (layers.length === 1) display.push(base)
    else {
      const text = fragments
        .slice(start, i + 1)
        .map((part) => part.text)
        .join('')
      display.push({ kind: 'stack', text, layers })
    }
  }

  return display
}
