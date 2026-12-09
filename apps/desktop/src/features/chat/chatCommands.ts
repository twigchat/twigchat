const commands = [
  { name: '/w', aliases: ['/whisper'], description: '/w username (open a private whisper)' },
  {
    name: '/color',
    aliases: [],
    description: '/color [color] (view or change your Twitch name color)',
  },
  { name: '/me', aliases: [], description: '/me message (send an action)' },
  { name: '/user', aliases: [], description: '/user username (open a profile)' },
  { name: '/help', aliases: [], description: '/help (list available commands)' },
] as const

export const commandHelp =
  'Available commands: ' + commands.map(({ description }) => description).join('; ') + '.'

export function matchingCommands(text: string) {
  if (!/^\s*\/[a-z]*$/i.test(text)) return []

  const prefix = text.trimStart().toLowerCase()

  return commands.filter(({ name, aliases }) =>
    [name, ...aliases].some((alias) => alias.startsWith(prefix)),
  )
}

export function parseChatCommand(text: string) {
  const match = /^\s*(\/\S*)\s*([\s\S]*)$/.exec(text)

  if (!match) return

  const word = match[1].toLowerCase()
  const command = commands.find(({ name, aliases }) =>
    [name, ...aliases].some((alias) => word === alias),
  )

  return { name: command?.name, word, argument: match[2].trim() }
}
