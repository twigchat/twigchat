import { watch, type Ref } from 'vue'
import type { ChannelHistory } from './conversation'

const artworkWaitMs = 2800

export function useInitialChat(
  channel: () => ChannelHistory | undefined,
  viewport: Readonly<Ref<HTMLElement | null>>,
  list: Readonly<Ref<HTMLElement | null>>,
) {
  watch(
    () => [channel(), channel()?.initialHistory] as const,
    ([owner, phase], _, cleanup) => {
      if (phase !== 'artwork' || !owner) return

      const deadline = performance.now() + artworkWaitMs
      let quietFrame = false
      let frame: number

      const check = (now: number) => {
        const view = viewport.value
        const rows = list.value
        if (!view || !rows) return

        const expired = now >= deadline
        // A text fallback can make older rows fit in the viewport at first paint.
        const top = view.getBoundingClientRect().top - (expired ? view.clientHeight : 0)
        let pendingIdentity = false
        const pendingImages: HTMLImageElement[] = []
        for (let row = rows.lastElementChild; row; row = row.previousElementSibling) {
          if (row.getBoundingClientRect().bottom < top) break

          pendingIdentity ||= row.classList.contains('preparing')
          for (const image of row.querySelectorAll<HTMLImageElement>(
            'img.chat-inline-emote, img.chat-gif',
          )) {
            if (image.complete && image.naturalWidth) continue

            pendingImages.push(image)
          }
        }

        if (expired) {
          // Vue applies the ordinary text fallback and reveals the list in the same update.
          for (const image of pendingImages) image.dispatchEvent(new Event('artwork-timeout'))
          owner.revealInitialHistory()
          return
        }

        const ready =
          !pendingIdentity &&
          !pendingImages.length &&
          !owner.initialEmotesPending &&
          document.fonts?.status !== 'loading'
        if (ready && quietFrame) owner.revealInitialHistory()
        else {
          // Give load handlers a frame to apply intrinsic dimensions before showing the list.
          quietFrame = ready
          frame = requestAnimationFrame(check)
        }
      }

      frame = requestAnimationFrame(check)
      cleanup(() => cancelAnimationFrame(frame))
    },
    { immediate: true, flush: 'post' },
  )
}
