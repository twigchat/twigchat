import { invoke } from '@tauri-apps/api/core'
import type { EmoteFragment } from './messageFragment'

export type EmoteCounts = Record<string, number>

export function createEmoteUsage(saved: EmoteCounts = {}) {
  const counts = new Map(Object.entries(saved))

  function apply(totals: EmoteCounts) {
    // Sends in different rooms can return out of order. These are lifetime totals.
    for (const [name, count] of Object.entries(totals)) {
      if (count > (counts.get(name) ?? 0)) counts.set(name, count)
    }
  }

  function rank(matches: EmoteFragment[]) {
    // A stable sort preserves the catalogue's provider and alphabetical tie order.
    if (counts.size) matches.sort((a, b) => (counts.get(b.text) ?? 0) - (counts.get(a.text) ?? 0))

    return matches
  }

  async function recordAfterLookup(names: string[]) {
    if (!names.length) return

    try {
      apply(await invoke<EmoteCounts>('record_emote_usage', { emoteNames: names }))
    } catch {
      // Chat has already been sent. A preference write cannot change its outcome.
    }
  }

  return { rank, apply, recordAfterLookup }
}

export type EmoteUsage = ReturnType<typeof createEmoteUsage>
