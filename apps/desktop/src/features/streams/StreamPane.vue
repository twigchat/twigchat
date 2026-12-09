<template>
  <section v-if="source" ref="pane" class="stream-pane" aria-label="Stream player">
    <iframe
      v-if="
        source.kind !== 'page' &&
        mountedPlayer === source.playerUrl &&
        !nativeEmbed &&
        scripts.saved.value
      "
      v-show="playerFits"
      :key="source.playerUrl"
      :src="source.playerUrl"
      :aria-label="source.title"
      sandbox="allow-scripts allow-same-origin allow-presentation"
      allow="autoplay; fullscreen; encrypted-media; picture-in-picture"
      allowfullscreen
      referrerpolicy="strict-origin-when-cross-origin"
    />
    <p v-if="source.kind === 'twitch' && !fits">Enlarge the window to watch here.</p>
    <p v-else-if="failed || (scripts.error.value && !scripts.saved.value)" role="alert">
      Couldn't open this stream link.
    </p>
  </section>
</template>

<script setup lang="ts">
import { computed, inject, shallowRef, ref, useTemplateRef, watch } from 'vue'
import { isTauri } from '@tauri-apps/api/core'
import { userScriptsKey } from '../settings/userScripts'
import type { StreamSource } from './streamSource'
import { useStreamLinkPane, type PaneBounds } from './useStreamLinkPane'

const props = defineProps<{
  source?: StreamSource
  viewerId?: string | null
  kickViewerId?: string | null
}>()

const pane = useTemplateRef('pane')
const fits = ref(false)
const playerFits = computed(() => props.source?.kind === 'kick' || fits.value)
const mountedPlayer = ref<string>()
const bounds = shallowRef<PaneBounds | null>(null)
const { set, failed } = useStreamLinkPane()
const scripts = inject(userScriptsKey)!
const nativeEmbed = computed(() => isTauri() && scripts.hasEnabledFrameScripts.value)
watch(
  () => props.source,
  (source) => {
    if (source) void scripts.load()
  },
  { immediate: true },
)

watch(
  pane,
  (element, _, cleanup) => {
    bounds.value = null
    fits.value = false

    if (!element) return

    const measure = () => {
      const rect = element.getBoundingClientRect()
      const scale = window.devicePixelRatio
      const x = Math.round(rect.left * scale)
      const y = Math.round(rect.top * scale)
      const width = Math.round(rect.right * scale) - x
      const height = Math.round(rect.bottom * scale) - y
      const previous = bounds.value

      fits.value = rect.width >= 400 && rect.height >= 300

      if (
        previous?.x === x &&
        previous.y === y &&
        previous.width === width &&
        previous.height === height
      ) {
        return
      }

      bounds.value = { x, y, width, height }
    }

    const observer = new ResizeObserver(measure)
    observer.observe(element)
    window.addEventListener('resize', measure)
    measure()
    cleanup(() => {
      observer.disconnect()
      window.removeEventListener('resize', measure)
    })
  },
  { flush: 'post' },
)

watch([() => props.source, playerFits], ([source, largeEnough]) => {
  // Twitch checks minimum dimensions at startup. Resizing an open player must keep its document.
  const url = source?.kind === 'page' ? undefined : source?.playerUrl
  if (largeEnough || url !== mountedPlayer.value)
    mountedPlayer.value = largeEnough ? url : undefined
})

watch(
  [
    () => props.source,
    bounds,
    () => (props.source?.platform === 'kick' ? props.kickViewerId : props.viewerId),
    nativeEmbed,
    mountedPlayer,
    playerFits,
    scripts.revision,
  ],
  ([source, area, viewerId, scripted, player, visible, revision]) => {
    const embed = !!source && source.kind !== 'page' && scripted && player === source.playerUrl
    if (source && (source.kind === 'page' || embed) && viewerId !== undefined) {
      void set({
        url: source.playerUrl,
        platform: source.platform,
        bounds: area,
        viewerId,
        embed,
        hidden: embed && !visible,
        scriptsRevision: revision,
      })
    } else {
      void set(null)
    }
  },
  // A refreshed app starts on Home and can inherit a native pane from its previous document.
  { flush: 'post', immediate: true },
)
</script>

<style scoped>
.stream-pane {
  display: grid;
  place-items: center;
  min-width: 0;
  min-height: 0;
  background: var(--color-player-surface);
}

iframe {
  display: block;
  width: 100%;
  height: 100%;
  border: 0;
}

p {
  margin: 0;
  padding: var(--space-2);
  font-size: var(--text-small);
  color: var(--color-text-muted);
}
</style>
