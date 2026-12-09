import type { ChatLine } from './conversation'

const clock = new Intl.DateTimeFormat(undefined, {
  hour: '2-digit',
  minute: '2-digit',
  hourCycle: 'h23',
})
const dated = new Intl.DateTimeFormat(undefined, {
  dateStyle: 'short',
  timeStyle: 'short',
  hourCycle: 'h23',
})

export function chatMessageProps(line: ChatLine, includeDate = false) {
  return {
    user: line.senderName,
    senderId: line.senderId,
    mentionedUserIds: line.mentionedUserIds,
    senderColor: line.senderColor,
    action: line.action,
    senderAvatarUrl: line.senderAvatarUrl,
    kickBadges: line.kickBadges,
    badges: line.badges,
    highlight: line.highlight,
    time: (includeDate ? dated : clock).format(new Date(line.timestamp)),
    text: line.text,
    notice: line.notice,
    noticeChatters:
      line.notice && !line.system ? [line, ...(line.noticeChatters ?? [])] : line.noticeChatters,
    system: line.system,
    fragments: line.fragments,
    deleted: line.deleted,
    replyParent: line.replyParent,
  }
}
