import { invoke, isTauri } from '@tauri-apps/api/core'
import { onUnmounted, ref } from 'vue'
import type { StreamSource } from './streamSource'

export interface PaneBounds {
  x: number
  y: number
  width: number
  height: number
}

interface Page {
  platform: StreamSource['platform']
  viewerId: string | null
  url: string
  bounds: PaneBounds | null
  embed?: boolean
  hidden?: boolean
  scriptsRevision?: number
}

export function useStreamLinkPane() {
  const failed = ref(false)
  let desired: Page | null | undefined
  let syncing = false

  async function set(page: Page | null) {
    if (!isTauri() || desired === page) return

    desired = page
    failed.value = false
    if (syncing) return

    syncing = true
    // Creating a native view can outlast a resize, a source switch or a click on Home.
    // Finish that operation, then apply only the latest requested state.
    let sent: Page | null
    do {
      sent = desired
      try {
        await invoke('set_stream_link_pane', { page: sent })
      } catch {
        failed.value = !!sent && sent === desired
      }
    } while (sent !== desired)
    syncing = false
  }

  onUnmounted(() => void set(null))

  return { set, failed }
}
