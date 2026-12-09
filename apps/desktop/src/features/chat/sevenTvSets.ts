import { invoke } from '@tauri-apps/api/core'
import type { Artwork, Catalogue } from './publicEmotes'

type Entries = Record<string, Artwork | null>
export type Lookup =
  | { kind: 'ready'; setId: string | null; emotes: Entries }
  | { kind: 'bound'; setId: string }

export const refreshInterval = 15 * 60_000

interface SharedSet {
  owners: Set<string>
  leftDuringRead: Set<string>
  revision: number
  expires: number
  pending: boolean
  catalogue: Promise<Catalogue>
}

export class SevenTvSets {
  private sets = new Map<string, SharedSet>()
  private revision = 0

  beginLookup() {
    return ++this.revision
  }

  read(owner: string, result: Lookup, revision: number): Promise<Catalogue> {
    const id = result.setId

    if (id === null) return Promise.resolve(new Map())

    const cached = this.sets.get(id)
    const newerEmbedded = result.kind === 'ready' && (!cached || revision >= cached.revision)

    if (
      cached &&
      !cached.leftDuringRead.has(owner) &&
      !newerEmbedded &&
      (cached.pending || cached.expires > Date.now())
    ) {
      cached.owners.add(owner)

      return cached.catalogue
    }

    const entries =
      result.kind === 'ready'
        ? Promise.resolve(result.emotes)
        : invoke<Entries>('get_seven_tv_set', { setId: id })
    const slot: SharedSet = {
      owners: new Set([owner]),
      leftDuringRead: new Set(),
      revision,
      expires: Date.now() + refreshInterval,
      pending: true,
      catalogue: entries.then(
        (values) => {
          slot.pending = false

          return new Map(Object.entries(values))
        },
        (error: unknown) => {
          if (this.sets.get(id) === slot) this.sets.delete(id)
          throw error
        },
      ),
    }
    this.sets.set(id, slot)

    return slot.catalogue
  }

  release(owner: string, id: string | null) {
    if (id === null) return

    const slot = this.sets.get(id)

    if (!slot?.owners.delete(owner)) return

    if (!slot.owners.size) this.sets.delete(id)
    else if (slot.pending) slot.leftDuringRead.add(owner)
  }
}
