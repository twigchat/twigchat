import type { Chatter, NoticeChatter } from './conversation'

type NoticePart = { text: string; chatter?: Chatter }
type NameMatch = { text: string; start: number; chatter: NoticeChatter }

export function noticeText(text: string, chatters?: readonly NoticeChatter[]): NoticePart[] {
  if (!chatters?.length) return [{ text }]

  const names = new Map<string, NoticeChatter | null>()

  for (const chatter of chatters) {
    for (const name of [chatter.senderName, chatter.senderLogin]) {
      const key = name?.trim().toLowerCase()

      if (!key) continue

      const previous = names.get(key)
      const sameChatter =
        previous &&
        (previous.senderId && chatter.senderId
          ? previous.senderId === chatter.senderId
          : previous.senderLogin?.toLowerCase() === chatter.senderLogin?.toLowerCase())
      names.set(key, previous === undefined || sameChatter ? chatter : null)
    }
  }

  if (!names.size) return [{ text }]

  const alternatives = [...names.keys()]
    .sort((a, b) => b.length - a.length)
    .map((name) => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
    .join('|')
  const word = '[\\p{L}\\p{M}\\p{N}_-]'
  const pattern = new RegExp(`(?<!${word})(?:${alternatives})(?!${word})`, 'giu')
  const candidates = new Map<string, NameMatch[]>()

  for (const match of text.matchAll(pattern)) {
    const chatter = names.get(match[0].toLowerCase())

    if (!chatter || (chatter.startsNotice && match.index !== 0)) continue

    const identity = chatter.senderId || chatter.senderLogin?.toLowerCase()

    if (!identity) continue

    const occurrences = candidates.get(identity) ?? []
    occurrences.push({ text: match[0], start: match.index, chatter })
    candidates.set(identity, occurrences)
  }

  // A name can also be a word in the sentence. Prefer its displayed spelling
  // and leave ties as text when the notice gives no position.
  const matches = [...candidates.values()]
    .flatMap((occurrences) => {
      const displayNames = occurrences.filter(({ text, chatter }) => text === chatter.senderName)
      const preferred = displayNames.length ? displayNames : occurrences

      return preferred.length === 1 ? preferred : []
    })
    .sort((a, b) => a.start - b.start)
  const parts: NoticePart[] = []
  let start = 0

  for (const match of matches) {
    if (match.start > start) parts.push({ text: text.slice(start, match.start) })
    parts.push({ text: match.text, chatter: match.chatter })
    start = match.start + match.text.length
  }

  if (start < text.length) parts.push({ text: text.slice(start) })

  return parts
}
