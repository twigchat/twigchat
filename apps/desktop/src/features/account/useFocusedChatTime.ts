import { invoke } from '@tauri-apps/api/core'
import { onMounted, onUnmounted, ref, watch } from 'vue'
import type { ChannelProfile } from '../home/useJoinedChannels'

type FocusedChannel = Pick<ChannelProfile, 'platform' | 'id' | 'login'>

export function useFocusedChatTime(visibleChannel: () => FocusedChannel | undefined) {
  const foreground = ref(false)

  function updateForeground() {
    foreground.value = document.visibilityState === 'visible' && document.hasFocus()
  }

  function pause() {
    foreground.value = false
  }

  // A brief blur and refocus must reach the native clock in order.
  let pending = Promise.resolve()
  function report(chat: FocusedChannel | null) {
    const channel = chat && { platform: chat.platform, id: chat.id, login: chat.login }

    pending = pending.then(() => invoke<void>('set_chat_focused', { channel })).catch(() => {})
  }

  const active = () => (foreground.value ? (visibleChannel() ?? null) : null)
  // Home also clears an unfinished interval if the WebView was reloaded.
  watch(active, report, { immediate: true, flush: 'sync' })

  onMounted(() => {
    window.addEventListener('focus', updateForeground)
    window.addEventListener('blur', pause)
    window.addEventListener('pagehide', pause)
    document.addEventListener('visibilitychange', updateForeground)
    updateForeground()
  })

  onUnmounted(() => {
    window.removeEventListener('focus', updateForeground)
    window.removeEventListener('blur', pause)
    window.removeEventListener('pagehide', pause)
    document.removeEventListener('visibilitychange', updateForeground)
    if (active()) report(null)
  })
}
