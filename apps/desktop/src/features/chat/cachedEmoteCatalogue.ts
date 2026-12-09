import { invoke } from '@tauri-apps/api/core'
import { shallowRef } from 'vue'
import type { Artwork, Catalogue } from './publicEmotes'

const cacheLifetime = 15 * 60_000
const retryDelay = 60_000

type CatalogueCommand = 'get_better_ttv_emotes' | 'get_franker_face_z_emotes'

export function cachedEmoteCatalogue(command: CatalogueCommand, broadcasterId?: string) {
  return cachedCatalogue(() => invoke<Record<string, Artwork>>(command, { broadcasterId }))
}

export function cachedCatalogue<Args extends unknown[]>(
  load: (...args: Args) => Promise<Record<string, Artwork | null>>,
  initial: Catalogue = new Map(),
) {
  const current = shallowRef(initial)
  let nextRead = 0
  let pending: Promise<Catalogue> | undefined

  function read(...args: Args) {
    if (pending) return pending
    if (Date.now() < nextRead) return Promise.resolve(current.value)

    pending = load(...args)
      .then((entries) => {
        current.value = new Map(Object.entries(entries))
        nextRead = Date.now() + cacheLifetime

        return current.value
      })
      .catch(() => {
        nextRead = Date.now() + retryDelay

        return current.value
      })
      .finally(() => {
        pending = undefined
      })

    return pending
  }

  return { read, snapshot: () => current.value, pending: () => pending }
}

export type CachedCatalogue = ReturnType<typeof cachedCatalogue>
