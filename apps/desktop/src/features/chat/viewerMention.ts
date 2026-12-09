import type { TwitchMessage } from './conversation'
import type { ComputedRef, InjectionKey } from 'vue'
import type { ChannelAccess } from '../account/useTwitchAccount'

type MentionedMessage = Pick<TwitchMessage, 'text' | 'mentionedUserIds' | 'replyParent'>

export function viewerMention(id: string, login: string, kick = false) {
  const characters = kick ? 'a-z0-9_-' : 'a-z0-9_'
  const name = new RegExp(`^[${characters}]+$`, 'i').test(login)
    ? new RegExp(`(?:^|[^${characters}])${login}(?![${characters}])`, 'i')
    : undefined
  const username = login.toLowerCase()

  return ({ text, mentionedUserIds, replyParent }: MentionedMessage) => {
    // Kick's direct feed can supply only the parent author's username.
    const repliedToViewer = replyParent?.senderId
      ? replyParent.senderId === id
      : kick && replyParent?.senderName.toLowerCase() === username
    return repliedToViewer || mentionedUserIds?.includes(id) === true || name?.test(text) === true
  }
}

export function incomingViewerMention(access?: ChannelAccess) {
  if (access?.kind !== 'viewer') return

  const mentions = viewerMention(access.viewerId, access.viewerLogin, access.platform === 'kick')
  return (message: MentionedMessage & { senderId?: string }) =>
    message.senderId !== access.viewerId && mentions(message)
}

export const viewerMentionKey: InjectionKey<ComputedRef<ReturnType<typeof incomingViewerMention>>> =
  Symbol('viewer mention in channel chat')
