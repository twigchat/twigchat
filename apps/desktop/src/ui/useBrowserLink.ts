import { invoke, isTauri } from '@tauri-apps/api/core'
import { ref } from 'vue'

export function useBrowserLink() {
  const linkError = ref(false)

  async function openLink(event: MouseEvent, url: string) {
    if (!isTauri()) return

    event.preventDefault()
    try {
      await invoke('open_chat_link', { url })
      linkError.value = false
    } catch {
      linkError.value = true
    }
  }

  return { linkError, openLink }
}
