import type { ChatLine } from './conversation'
import { mentionSyntax } from './mentionSyntax'

export function recentChatters(messages: readonly ChatLine[], prefix: string, kick: boolean) {
  const matches: string[] = []
  const seen = new Set<string>()
  const query = prefix.toLowerCase()
  const valid = mentionSyntax(kick).login

  for (let index = messages.length - 1; index >= 0 && matches.length < 5; index--) {
    const { senderId, senderLogin } = messages[index]

    if (!senderLogin || seen.has(senderId)) continue

    seen.add(senderId)
    const login = senderLogin.toLowerCase()

    if (valid.test(login) && login.startsWith(query) && !matches.includes(login))
      matches.push(login)
  }

  return matches
}
