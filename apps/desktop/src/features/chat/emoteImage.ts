import type { EmoteArtwork, EmoteFragment } from './messageFragment'

const pendingUpgrades = new WeakMap<HTMLImageElement, HTMLImageElement>()

export function sameEmoteArtwork(current: EmoteArtwork, previous?: EmoteArtwork) {
  return (
    current.src === previous?.src &&
    current.srcset === previous.srcset &&
    current.fallbackSrc === previous.fallbackSrc &&
    current.previewSrc === previous.previewSrc &&
    current.width === previous.width &&
    current.height === previous.height
  )
}

function upgradeCachedImage(image: HTMLImageElement, candidates: string) {
  const width = Math.ceil(image.getBoundingClientRect().width)
  if (!width) return

  const upgrade = new Image()
  pendingUpgrades.set(image, upgrade)
  upgrade.sizes = `${width}px`
  upgrade.srcset = candidates

  // Keep the draft tier visible while the browser loads a different candidate.
  void upgrade.decode().then(
    () => {
      if (pendingUpgrades.get(image) !== upgrade) return

      pendingUpgrades.delete(image)
      image.src = upgrade.currentSrc
      image.srcset = candidates
    },
    () => {
      if (pendingUpgrades.get(image) === upgrade) pendingUpgrades.delete(image)
    },
  )
}

export function loadEmoteImage(
  image: HTMLImageElement,
  emote: EmoteFragment,
  unavailable: () => void,
) {
  pendingUpgrades.delete(image)
  image.loading = 'lazy'
  image.dataset.emotePreview = emote.previewSrc || emote.src

  const candidates = emote.srcset
  const cachedSrc = candidates ? emote.cachedSrc : undefined
  let loadingCached = !!cachedSrc
  if (candidates) {
    const ratio = emote.width && emote.height ? emote.width / emote.height : 1
    image.style.setProperty('--emote-aspect', String(ratio))
    image.sizes = 'auto'
    if (cachedSrc) image.removeAttribute('srcset')
    else image.srcset = candidates
    // Older Twitch emotes and some BetterTTV entries have no intrinsic dimensions in the catalogue.
    image.onload = () => {
      image.onload = null
      const useCached = loadingCached
      loadingCached = false
      const actual = image.naturalHeight ? image.naturalWidth / image.naturalHeight : ratio
      if (Math.abs(image.naturalWidth - image.naturalHeight * ratio) <= 1) {
        if (useCached) upgradeCachedImage(image, candidates)
        return
      }
      image.style.setProperty('--emote-aspect', String(actual))
      if (!useCached && !image.srcset) return
      // The CDN tiers for these entries describe square emotes. Correct their widths with the box
      // so learning that an emote is wide doesn't trigger a second, unnecessarily large download.
      const fitted = candidates.replace(
        / (\d+)w(?=, |$)/g,
        (_, width: string) => ` ${Math.max(1, Math.round((Number(width) * actual) / ratio))}w`,
      )
      if (useCached) upgradeCachedImage(image, fitted)
      else image.srcset = fitted
    }
  } else {
    image.removeAttribute('sizes')
    image.removeAttribute('srcset')
    image.onload = null
  }

  image.onerror = () => {
    if (loadingCached && candidates) {
      loadingCached = false
      image.src = emote.src
      image.srcset = candidates
      return
    }
    if (image.hasAttribute('srcset')) {
      const failedBase = !image.currentSrc || image.currentSrc === image.src
      image.removeAttribute('srcset')
      // Keep the reserved footprint while the compact or static image is pending.
      if (!failedBase) return // Removing the candidates retries the original src.
    }
    if (emote.fallbackSrc && image.getAttribute('src') !== emote.fallbackSrc)
      image.src = emote.fallbackSrc
    else {
      image.onerror = null
      unavailable()
    }
  }
  image.src = cachedSrc || emote.src
}
