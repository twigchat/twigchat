import { groupEmotes, type MessageFragment } from './messageFragment'
import { mentionSyntax } from './mentionSyntax'

type LinkPart = { kind: 'link'; text: string; href: string }
type MentionPart = { kind: 'mention'; text: string; login: string }
type TextPart = { kind: 'text'; text: string }

function linkLabel(token: string) {
  const closing: Record<string, string> = { '(': ')', '[': ']', '{': '}' }
  const excess: Record<string, number> = { ')': 0, ']': 0, '}': 0 }
  for (const char of token) {
    if (closing[char]) excess[closing[char]]--
    else if (char in excess) excess[char]++
  }
  let end = token.length
  while (end > 0) {
    const last = token[end - 1]
    if (excess[last] > 0) excess[last]--
    else if (!'.,!?:;”\u2019'.includes(last)) break
    end--
  }
  return token.slice(0, end)
}

function splitLinks(text: string): (TextPart | LinkPart)[] {
  const parts: (TextPart | LinkPart)[] = []
  const candidates =
    /(?:^|[\s([{<"'“])((?:https?:\/\/|(?:[\p{L}\p{N}-]+\.)+[\p{L}]{2,}(?=[:/?#\s.,;!?)\]}>"']|$))[^\s<>"']*)/giu
  let offset = 0

  for (const match of text.matchAll(candidates)) {
    const label = linkLabel(match[1])
    const address = /^https?:\/\//i.test(label) ? label : 'https://' + label
    let url: URL
    try {
      url = new URL(address)
    } catch {
      continue
    }
    if (!url.hostname || url.username || url.password || label.includes('\\')) continue

    const start = match.index + match[0].length - match[1].length
    if (start > offset) parts.push({ kind: 'text', text: text.slice(offset, start) })
    parts.push({ kind: 'link', text: label, href: url.href })
    offset = start + label.length
  }

  if (offset < text.length) parts.push({ kind: 'text', text: text.slice(offset) })
  return parts
}

function splitMentions(part: TextPart, pattern: RegExp): (TextPart | MentionPart)[] {
  const parts: (TextPart | MentionPart)[] = []
  let start = 0
  for (const hit of part.text.matchAll(pattern)) {
    const end = hit.index + hit[0].length
    const index = end - hit[1].length
    if (index > start) parts.push({ kind: 'text', text: part.text.slice(start, index) })
    parts.push({ kind: 'mention', text: hit[1], login: hit[2].toLowerCase() })
    start = end
  }
  if (!parts.length) return [part]
  if (start < part.text.length) parts.push({ kind: 'text', text: part.text.slice(start) })
  return parts
}

export function chatBody(text: string, fragments?: readonly MessageFragment[], kick = false) {
  const grouped = groupEmotes(fragments)
  if (!text.includes('.') && !text.includes('://') && !text.includes('@')) return grouped

  const parts = grouped ?? [{ kind: 'text' as const, text }]
  const mentions = mentionSyntax(kick)
  return parts.flatMap<(typeof parts)[number] | LinkPart | MentionPart>((part) => {
    if (
      part.kind === 'literal' &&
      part.text.startsWith('@') &&
      mentions.login.test(part.text.slice(1))
    )
      return [{ kind: 'mention', text: part.text, login: part.text.slice(1).toLowerCase() }]
    if (part.kind !== 'text') return [part]

    return splitLinks(part.text).flatMap<TextPart | LinkPart | MentionPart>((token) =>
      token.kind === 'text' && token.text.includes('@')
        ? splitMentions(token, mentions.inText)
        : [token],
    )
  })
}
