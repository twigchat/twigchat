import builtInTerms from '../../../../../data/weeb-filter.json'
import type { TwitchMessage } from './conversation'
import { viewerMention } from './viewerMention'

export interface ChatFilters {
  terms: readonly string[]
  users: readonly string[]
  weebFilter: boolean
}

export const emptyFilters: ChatFilters = { terms: [], users: [], weebFilter: false }
type FilteredMessage = Pick<
  TwitchMessage,
  'text' | 'senderName' | 'senderLogin' | 'mentionedUserIds' | 'replyParent'
>
export type MessageVisibility = (message: FilteredMessage) => boolean

export function messageVisibility(
  filters: ChatFilters,
  viewer?: { id: string; login: string } | null,
  kick = false,
): MessageVisibility {
  const terms = (filters.weebFilter ? [...filters.terms, ...builtInTerms] : filters.terms)
    .filter(Boolean)
    .map((term) => term.toLowerCase())
  const users = new Set(filters.users.map((login) => login.toLowerCase()))

  if (!terms.length && !users.size) return () => true

  const mentionsViewer = viewer && viewerMention(viewer.id, viewer.login, kick)
  // History rows are immutable. Reuse each decision until the filters or viewer change.
  const decisions = new WeakMap<FilteredMessage, boolean>()

  return (message) => {
    const cached = decisions.get(message)

    if (cached !== undefined) return cached

    const text = message.text.toLowerCase()
    const sender = (message.senderLogin || message.senderName).toLowerCase()
    const hidden = users.has(sender) || terms.some((term) => text.includes(term))
    const visible = !hidden || mentionsViewer?.(message) === true

    decisions.set(message, visible)

    return visible
  }
}
