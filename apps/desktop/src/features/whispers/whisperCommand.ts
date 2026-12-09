export function isWhisperCommand(text: string) {
  return /^\s*\/(?:w|whisper)(?:\s|$)/i.test(text)
}

export function parseWhisperCommand(text: string) {
  const match = /^\s*\/(?:w|whisper)\s+@?([a-z0-9_]{1,25})(?:\s+([\s\S]*))?$/i.exec(text)
  if (match) return { login: match[1].toLowerCase(), draft: match[2] ?? '' }
}
