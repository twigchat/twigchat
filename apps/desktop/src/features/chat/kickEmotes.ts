import defaultEmotes from '../../../../../data/kick-default-emotes.json'
import { matchingWords, type DraftEmotes } from './draft'
import type { MessageFragment } from './messageFragment'
import type { Catalogue } from './publicEmotes'

export const kickDefaultArtwork: Catalogue = new Map(
  Object.entries(defaultEmotes).map(([name, id]) => [
    name,
    { id, src: `https://files.kick.com/emotes/${id}/fullsize` },
  ]),
)

export function encodeKickEmotes(text: string, find: DraftEmotes['find']) {
  const fragments: MessageFragment[] = []
  let content = ''
  let start = 0

  for (const { name, start: index, end, match } of matchingWords(text, (name) => {
    const emote = find(name)
    if (emote?.kickEmoteId) return { id: emote.kickEmoteId, src: emote.src }
  })) {
    const before = text.slice(start, index)
    if (before) fragments.push({ kind: 'text', text: before })
    fragments.push({ kind: 'emote', text: name, src: match.src })
    content += `${before}[emote:${match.id}:${name}]`
    start = end
  }

  if (!fragments.length) return

  const after = text.slice(start)
  if (after) fragments.push({ kind: 'text', text: after })
  return { content: content + after, fragments }
}
