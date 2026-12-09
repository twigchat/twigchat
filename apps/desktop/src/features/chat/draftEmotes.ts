import type { DraftEmotes } from './draft'
import type { EmoteUsage } from './emoteUsage'
import type { EmoteFragment } from './messageFragment'
import type { RoomEmotes } from './roomEmotes'
import type { Catalogue } from './publicEmotes'

type NamedArtwork = readonly [string, Omit<EmoteFragment, 'kind' | 'text'> | null]

export function matchingEmotes(entries: Iterable<NamedArtwork>, word: string) {
  // Uppercasing folds both forms of Greek sigma the same way, even at the end of a prefix.
  const uppercasePrefix = word.toUpperCase()
  const lowercasePrefix = word.toLowerCase()
  const matches: EmoteFragment[] = []

  for (const [name, art] of entries) {
    if (
      art &&
      (name.toUpperCase().startsWith(uppercasePrefix) ||
        name.toLowerCase().startsWith(lowercasePrefix))
    )
      matches.push({ ...art, kind: 'emote', text: name })
  }

  return matches.sort((a, b) => a.text.localeCompare(b.text, 'en'))
}

export function draftCatalogue(
  usage: EmoteUsage,
  room?: RoomEmotes,
  viewerTwitch?: ReadonlyMap<string, EmoteFragment>,
  personalSevenTv?: Catalogue,
): DraftEmotes {
  const findPublic = room?.current()
  const kickDefaults = room?.kickDefaults?.snapshot()

  function groups(prefix: string) {
    const providers = room?.active() ? room.suggest(prefix, personalSevenTv) : []

    if (room?.active() && kickDefaults)
      providers.push({ provider: 'Kick', emotes: matchingEmotes(kickDefaults, prefix) })

    if (viewerTwitch)
      providers.push({ provider: 'Twitch', emotes: matchingEmotes(viewerTwitch, prefix) })

    const names = new Set<string>()

    return providers.map(({ provider, emotes }) => ({
      provider,
      emotes: emotes.filter(({ text, hidden }) => {
        if (names.has(text)) return false
        names.add(text)

        return !hidden
      }),
    }))
  }

  return {
    browse() {
      return groups('')
    },
    find(name) {
      if (room?.active()) {
        const art = personalSevenTv?.get(name) ?? findPublic?.(name)
        if (art) return { kind: 'emote', text: name, ...art }

        const native = kickDefaults?.get(name)
        if (native) return { kind: 'emote', text: name, ...native, kickEmoteId: native.id }
      }

      return viewerTwitch?.get(name)
    },
    suggest(prefix) {
      return usage.rank(groups(prefix).flatMap((group) => group.emotes))
    },
  }
}
