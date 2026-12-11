import data from 'emojibase-data/en/compact.json'

export const emojiCatalogue = data
  // Ungrouped entries are individual regional indicators, rather than complete flags.
  .filter((emoji) => emoji.group !== undefined)
  .flatMap((emoji) => [
    emoji,
    ...(emoji.skins ?? []).map((skin) => ({ ...skin, tags: emoji.tags })),
  ])
  .map(({ unicode: text, label, tags }) => ({
    kind: 'emoji' as const,
    text,
    label: label.replaceAll('\u2019', "'"),
    search: [label, ...(tags ?? [])].join(' ').toLowerCase().replaceAll('\u2019', "'"),
  }))

export type UnicodeEmoji = (typeof emojiCatalogue)[number]
