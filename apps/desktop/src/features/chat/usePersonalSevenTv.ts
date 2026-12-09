import { invoke } from '@tauri-apps/api/core'
import { computed, watch, type Ref } from 'vue'
import type { ChannelAccess } from '../account/useTwitchAccount'
import type { ChannelReader } from '../home/channelReader'
import { cachedCatalogue, type CachedCatalogue } from './cachedEmoteCatalogue'
import { matchingWords } from './draft'
import type { Artwork, Catalogue, SentEmotes } from './publicEmotes'

export interface ViewerSevenTv extends CachedCatalogue {
  forSend(text: string): SentEmotes | undefined
}

function personalEmotesForSend(viewerId: string, loaded: Catalogue, text: string) {
  if (!loaded.size) return

  const emotes = new Map<string, Artwork>()
  for (const { name, match } of matchingWords(text, (name) => loaded.get(name)))
    emotes.set(name, match)

  if (emotes.size) return { viewerId, emotes }
}

export function usePersonalSevenTv(
  access: Ref<ChannelAccess>,
  active: () => ChannelReader | undefined,
) {
  const catalogue = computed(() => {
    const session = access.value

    if (session.kind !== 'viewer') return

    const { viewerId, generation } = session

    const catalogue = cachedCatalogue(() =>
      session.platform === 'kick'
        ? invoke<Record<string, Artwork | null>>('get_kick_personal_seven_tv_emotes', { viewerId })
        : invoke<Record<string, Artwork | null>>('get_personal_seven_tv_emotes', {
            viewerId,
            generation,
          }),
    )

    return {
      ...catalogue,
      forSend: (text: string) => personalEmotesForSend(viewerId, catalogue.snapshot(), text),
    }
  })

  watch(
    [catalogue, () => active()?.channel?.membershipId, () => active()?.conversation],
    ([source, membership, room], _, cleanup) => {
      if (!source || !membership || !room) return

      room.setPersonalSevenTv(source)
      void source.read()
      cleanup(() => room.setPersonalSevenTv(undefined))
    },
    { immediate: true, flush: 'sync' },
  )
}
