import { invoke } from '@tauri-apps/api/core'
import { computed, ref, watch, type Ref } from 'vue'
import type { JoinedChannel } from '../home/useJoinedChannels'
import { streamSource, type PlayerChannel } from './streamSource'

export function useChannelPlayer(channels: Ref<JoinedChannel[]>, desktop: boolean) {
  const selected = ref<{ channel: PlayerChannel; url?: string }>()
  const editing = ref<string>()
  const editingChannel = computed(() =>
    channels.value.find((entry) => entry.membershipId === editing.value),
  )
  const source = computed(() => {
    const choice = selected.value
    if (!choice) return
    if (!choice.channel.membershipId) return streamSource(choice.channel)

    const channel = channels.value.find(
      (entry) => entry.membershipId === choice.channel.membershipId,
    )

    if (!channel) return
    if (!choice.url) return streamSource(channel)

    const link = channel.streamLinks?.find((item) => item.url === choice.url)

    if (link) return streamSource(channel, link)
  })

  let resize = Promise.resolve()
  const standaloneWidth = ref(window.innerWidth)
  const viewportWidth = ref(window.innerWidth)
  const sideBySide = computed(() => viewportWidth.value - standaloneWidth.value >= 400)

  watch(
    () => !!source.value,
    (open, _, onCleanup) => {
      if (open) {
        standaloneWidth.value = window.innerWidth
        const measure = () => {
          viewportWidth.value = window.innerWidth
        }
        measure()
        window.addEventListener('resize', measure)
        onCleanup(() => window.removeEventListener('resize', measure))
      }
      if (!open) selected.value = undefined
      if (desktop) {
        const titleHeight =
          document.querySelector('.title-bar')?.getBoundingClientRect().height ?? 0
        // Keep a rapid open/close in order. Manual sizing is still available if Windows declines.
        resize = resize
          .then(() => invoke<void>('fit_stream_window', { open, titleHeight }))
          .catch(() => {})
      }
    },
    { immediate: true },
  )

  function play(channel: PlayerChannel, url?: string) {
    selected.value = { channel, url }
  }

  return {
    source,
    standaloneWidth,
    sideBySide,
    play,
    editing,
    editingChannel,
    close: () => {
      selected.value = undefined
    },
  }
}
