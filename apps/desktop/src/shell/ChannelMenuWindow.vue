<template>
  <div class="workspace channel-menu-surface" :data-view="view" @contextmenu.prevent>
    <ChannelContextMenu v-if="menu" v-bind="menu" @action="finish" />
    <UiTooltip />
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref, shallowRef } from 'vue'
import UiTooltip from '../ui/UiTooltip.vue'
import ChannelContextMenu from './ChannelContextMenu.vue'
import type { ChannelMenuAction, ChannelMenuProps } from './channelMenu'

const menu = shallowRef<ChannelMenuProps>()
const view = ref('conversation')
const messages = new BroadcastChannel(location.hash.slice('#channel-menu='.length))
const listeners = new AbortController()
let finished = false
let scheduled = false
let lastShape = ''

function finish(action: ChannelMenuAction) {
  if (finished) return
  finished = true
  messages.postMessage({ action })
}

// Expose only painted controls to Windows. Clicks everywhere else still
// reach the player, sidebar or chat beneath this owned window.
function scheduleShape() {
  if (scheduled) return
  scheduled = true
  queueMicrotask(() => {
    scheduled = false
    const scale = devicePixelRatio
    const rects = Array.from(document.querySelectorAll('[role="menu"], [role="tooltip"]'), (el) => {
      const { left, top, right, bottom } = el.getBoundingClientRect()
      return [
        Math.floor(left * scale),
        Math.floor(top * scale),
        Math.ceil(right * scale),
        Math.ceil(bottom * scale),
      ]
    })
    const shape = JSON.stringify(rects)
    if (!rects.length || shape === lastShape || finished) return
    lastShape = shape
    messages.postMessage({ rects })
  })
}
const changes = new MutationObserver(scheduleShape)
const size = new ResizeObserver(scheduleShape)
function focusMenu() {
  const surface = document.querySelector<HTMLElement>('[role="menu"]')
  if (!finished && document.hasFocus() && surface && !surface.contains(document.activeElement)) {
    surface.focus({ preventScroll: true })
  }
}
onMounted(() => {
  messages.onmessage = ({ data }) => {
    if (data.presented) focusMenu()
    else if (data.menu) {
      menu.value = JSON.parse(data.menu)
      view.value = data.view
    }
  }
  changes.observe(document.body, { childList: true, subtree: true, attributes: true })
  size.observe(document.body)
  void document.fonts.ready.then(scheduleShape)
  const dismiss = () => finish({ type: 'close', restoreFocus: false })
  window.addEventListener('menu-deactivated', dismiss, { signal: listeners.signal })
  window.addEventListener('focus', focusMenu, { signal: listeners.signal })
  window.addEventListener(
    'blur',
    () => {
      window.setTimeout(() => {
        if (!document.hasFocus()) dismiss()
      }, 0)
    },
    { signal: listeners.signal },
  )
  window.addEventListener('pagehide', dismiss, { signal: listeners.signal })
  messages.postMessage({ ready: true })
})
onUnmounted(() => {
  listeners.abort()
  changes.disconnect()
  size.disconnect()
  messages.close()
})
</script>

<style scoped>
:global(html:has(.channel-menu-surface)) {
  background: transparent;
}
</style>
