import { createApp } from 'vue'
import { invoke, isTauri } from '@tauri-apps/api/core'

import App from './App.vue'
import SidebarTooltipWindow from './ui/SidebarTooltipWindow.vue'
import ChannelMenuWindow from './shell/ChannelMenuWindow.vue'
import type { EmoteCounts } from './features/chat/emoteUsage'
import './styles/tokens.css'
import './styles/base.css'

async function start() {
  document.addEventListener('contextmenu', (event) => {
    const target = event.target
    if (
      !(target instanceof Element) ||
      !target.closest('input, textarea, [contenteditable]:not([contenteditable="false"]), .message')
    ) {
      event.preventDefault()
    }
  })
  document.addEventListener('drop', (event) => {
    const types = event.dataTransfer?.types
    if (types?.includes('Files') || types?.includes('text/uri-list')) event.preventDefault()
  })
  const savedEmoteCounts = isTauri()
    ? await invoke<EmoteCounts>('get_emote_usage').catch(() => ({}))
    : {}
  createApp(App, { savedEmoteCounts }).mount('#app')
}

if (location.hash === '#sidebar-tooltip') createApp(SidebarTooltipWindow).mount('#app')
else if (location.hash.startsWith('#channel-menu=')) createApp(ChannelMenuWindow).mount('#app')
else void start()
