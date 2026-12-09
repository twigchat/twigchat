import { draftTrigger } from './draftTrigger'

export function notepadExpansion(
  field: HTMLElement,
  notes: Record<string, string>,
  space: boolean,
) {
  const match = draftTrigger(field, '!')

  if (!match) return

  const command = '!' + match.name
  const text = notes[command]

  if (text === undefined) return

  const hasLongerName = Object.keys(notes).some((key) => key !== command && key.startsWith(command))

  if (space === hasLongerName) return { range: match.range, text: space ? text + ' ' : text }
}
