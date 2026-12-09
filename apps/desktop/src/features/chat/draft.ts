import type { EmoteFragment } from './messageFragment'

// A committed name stays in the draft when the viewer who can use its artwork changes.
export type DraftPart = string | { text: string }
export type ResolvedDraftPart = string | EmoteFragment

export interface EmoteGroup {
  provider: string
  emotes: EmoteFragment[]
}

export interface DraftEmotes {
  find(name: string): EmoteFragment | undefined
  suggest(prefix: string): EmoteFragment[]
  browse(): EmoteGroup[]
}

export function draftText(parts: readonly DraftPart[]) {
  return parts.map((part) => (typeof part === 'string' ? part : part.text)).join('')
}

export function* matchingWords<T>(
  text: string,
  find: (name: string) => T,
  before = '',
  after = '',
) {
  for (const word of text.matchAll(/\S+/gu)) {
    const name = word[0]
    const end = word.index + name.length

    if (word.index === 0 && /\S$/u.test(before)) continue
    if (end === text.length && /^\S/u.test(after)) continue

    const match = find(name)

    if (match) yield { start: word.index, end, name, match }
  }
}

export function eligibleEmoteNames(text: string, available: (name: string) => boolean) {
  return Array.from(matchingWords(text, available), (word) => word.name)
}

export function resolveDraftText(
  text: string,
  emotes: DraftEmotes,
  before = '',
  after = '',
): ResolvedDraftPart[] {
  const parts: ResolvedDraftPart[] = []
  let start = 0

  for (const word of matchingWords(text, (name) => emotes.find(name), before, after)) {
    if (start < word.start) parts.push(text.slice(start, word.start))

    parts.push(word.match)
    start = word.end
  }

  if (start < text.length) parts.push(text.slice(start))

  return parts
}
