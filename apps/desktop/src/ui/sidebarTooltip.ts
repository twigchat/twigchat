import { invoke } from '@tauri-apps/api/core'

export interface SidebarTooltip {
  label: string
  thumbnail: string
  x: number
  y: number
  width: number
  height: number
}

export function useSidebarTooltip() {
  let latest: SidebarTooltip | null = null
  let syncing = false

  return async (tip: SidebarTooltip | null) => {
    if (JSON.stringify(tip) === JSON.stringify(latest)) return
    latest = tip
    if (syncing) return

    syncing = true
    try {
      let sent
      do {
        sent = latest
        await invoke('set_sidebar_tooltip', { tip: sent })
      } while (latest !== sent)
    } catch (error) {
      latest = null
      console.error('Could not display the sidebar tooltip', error)
    } finally {
      syncing = false
    }
  }
}
