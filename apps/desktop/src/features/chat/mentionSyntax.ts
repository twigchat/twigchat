function loginSyntax(punctuation: string) {
  const characters = 'A-Za-z0-9' + punctuation
  return {
    login: new RegExp(`^[${characters}]{1,25}$`),
    beforeCaret: new RegExp(`[${characters}]*$`),
    afterCaret: new RegExp(`^[${characters}]*`),
    inText: new RegExp(
      String.raw`(?:^|[\s([{<"'“])(@([${characters}]{1,25}))(?![\p{L}\p{N}@${punctuation}])`,
      'gu',
    ),
  }
}

const twitch = loginSyntax('_')
const kick = loginSyntax('_-')

export function mentionSyntax(onKick = false) {
  return onKick ? kick : twitch
}
