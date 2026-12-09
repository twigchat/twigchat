import type { TwitchMessage } from './conversation'
import type { EmoteArtwork, MessageFragment } from './messageFragment'

export interface Artwork extends EmoteArtwork {
  id: string
}

export type FindEmote = (name: string) => Artwork | null | undefined
export type Catalogue = ReadonlyMap<string, Artwork | null>

export interface SentEmotes {
  viewerId: string
  emotes: ReadonlyMap<string, EmoteArtwork>
}

export function resolveMessageEmotes(
  message: TwitchMessage,
  find: (name: string) => EmoteArtwork | null | undefined,
  replaceCatalogue = false,
): TwitchMessage {
  const parts = message.fragments

  if (!parts?.length) return message

  // Kick's native emote names are shorter than the markers in the original message.
  // Catalogue offsets and slices must use the same text as the displayed fragments.
  const text = parts.map((part) => part.text).join('')
  const words = text.matchAll(/\S+/gu)
  let result: MessageFragment[] | undefined
  let word = words.next().value
  let offset = 0

  for (let i = 0; i < parts.length; i++) {
    const part = parts[i]
    const start = offset
    const firstPart = i
    offset += part.text.length

    if (part.kind !== 'text') {
      const art =
        replaceCatalogue && part.kind === 'emote' && part.source === 'catalogue' && find(part.text)

      if (art) {
        result ??= parts.slice(0, i)
        result.push({ kind: 'emote', source: 'catalogue', text: part.text, ...art })
      } else result?.push(part)
      continue
    }

    // Twitch can split one word across adjacent ordinary fragments.
    while (parts[i + 1]?.kind === 'text') {
      i++
      offset += parts[i].text.length
    }

    let cursor = start

    while (word && word.index < offset) {
      const name = word[0]
      const end = word.index + name.length
      const art = word.index >= start && end <= offset ? find(name) : undefined

      if (art) {
        result ??= parts.slice(0, firstPart)
        if (cursor < word.index) result.push({ kind: 'text', text: text.slice(cursor, word.index) })
        result.push({ kind: 'emote', source: 'catalogue', text: name, ...art })
        cursor = end
      }
      word = words.next().value
    }

    if (result && cursor < offset) result.push({ kind: 'text', text: text.slice(cursor, offset) })
  }

  return result ? { ...message, fragments: result } : message
}
