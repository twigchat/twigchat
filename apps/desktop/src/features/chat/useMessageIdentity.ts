import { inject, onScopeDispose, ref, shallowRef, watch, watchEffect } from 'vue'
import { kickProfileAvatarsKey, profileAvatarsKey } from '../account/profileAvatars'
import { chatBadgeLookup } from './chatBadges'
import { useMessagePaint } from './useChatPresentation'

// Rows sharing a sender or badge also share the image download and decode.
interface CachedImage {
  loaded: boolean | Promise<boolean>
  retryAt?: number
}

const decoded = new Map<string, CachedImage>()
function decode(src: string) {
  const cached = decoded.get(src)

  if (cached && (!cached.retryAt || Date.now() < cached.retryAt)) return cached.loaded

  const image = new Image()
  image.referrerPolicy = 'no-referrer'
  image.src = src
  const result = image.decode().then(
    () => true,
    () => false,
  )
  const entry: CachedImage = { loaded: result }
  decoded.set(src, entry)
  void result.then((ok) => {
    entry.loaded = ok
    if (!ok) entry.retryAt = Date.now() + 60_000
  })
  if (decoded.size > 1024) decoded.delete(decoded.keys().next().value!)
  return result
}

interface Identity {
  ready: boolean
  avatar?: string
  badges: { key: string; artwork?: { title: string; src: string } }[]
}

export function useMessageIdentity(
  sender: () => string | undefined,
  badges: () => readonly string[] | undefined,
  awaitingEcho: () => boolean,
  suppliedAvatar: () => string | undefined,
  kick: () => boolean,
) {
  const twitchPhotos = inject(profileAvatarsKey, undefined)
  const kickPhotos = inject(kickProfileAvatarsKey, undefined)
  const profiles = () => (kick() ? kickPhotos : twitchPhotos)
  const lookup = inject(chatBadgeLookup, undefined)
  const identity = shallowRef<Identity>({ ready: false, badges: [] })
  // Kick can poll every four seconds. Its first send needs time to supply the color.
  const echoWaitMs = () => (kick() ? 5000 : 1000)
  // A send receipt has no badges. Give the chat delivery time to supply its identity.
  const waitForEcho = ref(awaitingEcho())
  watch(
    awaitingEcho,
    (pending, _, cleanup) => {
      waitForEcho.value = pending
      if (pending) {
        const timer = setTimeout(() => {
          waitForEcho.value = false
        }, echoWaitMs())
        cleanup(() => clearTimeout(timer))
      }
    },
    { immediate: true },
  )

  const schedule = useMessagePaint()
  let ready: (() => void) | undefined
  const paint = () => {
    ready?.()
    ready = undefined
  }
  let revealed = false
  let expired = false
  let deadline: ReturnType<typeof setTimeout> | undefined

  watch(
    [sender, profiles, suppliedAvatar],
    ([id, photos, supplied], _, onCleanup) => {
      if (!supplied && id && photos) onCleanup(photos.show(id))
    },
    { immediate: true },
  )

  watchEffect((onCleanup) => {
    if (expired) return
    const id = sender()
    const photos = profiles()
    const avatar = suppliedAvatar() || (id && photos?.url(id)) || undefined
    const entries = (badges() ?? []).map((key) => ({ key, artwork: lookup?.(key) }))
    const waiting =
      waitForEcho.value ||
      (!suppliedAvatar() && id && photos?.pending(id)) ||
      (entries.length && lookup?.pending?.())
    let current = true
    onCleanup(() => {
      current = false
    })

    const publish = (value: Identity) => {
      if (!current || expired) return
      ready = () => {
        if (!current || expired) return

        revealed = true
        clearTimeout(deadline)
        identity.value = value
      }
      schedule(paint)
    }
    const photo = avatar ? decode(avatar) : false
    const icons = entries.map((entry) => (entry.artwork ? decode(entry.artwork.src) : false))
    function finish(hasPhoto: boolean, loaded: boolean[]) {
      publish({
        ready: true,
        avatar: hasPhoto ? avatar : undefined,
        badges: entries.map((entry, i) => (loaded[i] ? entry : { key: entry.key })),
      })
    }
    if (
      !waiting &&
      typeof photo === 'boolean' &&
      icons.every((value) => typeof value === 'boolean')
    ) {
      finish(photo, icons)
      return
    }
    if (!revealed && deadline === undefined) {
      // A missing catalogue or CDN response must never swallow a chat message.
      deadline = setTimeout(
        () => {
          expired = true
          revealed = true
          ready = () => {
            identity.value = { ...identity.value, ready: true }
          }
          schedule(paint)
        },
        Math.max(2500, waitForEcho.value ? echoWaitMs() : 0),
      )
    }
    if (waiting) return

    void Promise.all([photo, Promise.all(icons)]).then(([hasPhoto, loaded]) =>
      finish(hasPhoto, loaded),
    )
  })
  onScopeDispose(() => {
    clearTimeout(deadline)
    ready = undefined
  })
  return identity
}
