<template>
  <ChannelContextMenu v-if="!detached" v-bind="menu" @action="emit('action', $event)" />
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'
import { invoke, isTauri } from '@tauri-apps/api/core'
import ChannelContextMenu from './ChannelContextMenu.vue'
import type { ChannelMenuAction, ChannelMenuProps } from './channelMenu'

const props = defineProps<{ menu: ChannelMenuProps; overPlayer: boolean }>()
const emit = defineEmits<{ action: [action: ChannelMenuAction] }>()
const detached = ref(false)

watch(
  () => props.overPlayer && isTauri(),
  (overPlayer, _, cleanup) => {
    detached.value = overPlayer
    if (!overPlayer) return

    const session = crypto.randomUUID()
    const messages = new BroadcastChannel(session)
    let active = true
    const sendMenu = () =>
      messages.postMessage({
        menu: JSON.stringify(props.menu),
        view: document.querySelector<HTMLElement>('.workspace')?.dataset.view,
      })
    messages.onmessage = async ({ data }) => {
      if (data.ready) sendMenu()
      else if (data.action) emit('action', data.action)
      else if (data.rects && (await opening) && active) {
        try {
          await invoke('present_channel_menu', { session, rects: data.rects })
          if (active) messages.postMessage({ presented: true })
        } catch (error) {
          console.error('Could not present the channel menu', error)
          if (active) emit('action', { type: 'close', restoreFocus: true })
        }
      }
    }
    const stop = watch(() => props.menu, sendMenu, { deep: true })
    const cancel = () => {
      if (detached.value) emit('action', { type: 'close', restoreFocus: false })
    }
    document.addEventListener('pointerdown', cancel, true)
    window.addEventListener('resize', cancel)
    const opening = invoke<boolean>('set_channel_menu', { session, open: true }).catch((error) => {
      console.error('Could not open the channel menu window', error)
      return false
    })
    void opening.then((opened) => {
      if (active && !opened) detached.value = false
    })
    cleanup(() => {
      active = false
      stop()
      messages.close()
      document.removeEventListener('pointerdown', cancel, true)
      window.removeEventListener('resize', cancel)
      void opening.then((opened) => opened && invoke('set_channel_menu', { session, open: false }))
    })
  },
  { immediate: true },
)
</script>
