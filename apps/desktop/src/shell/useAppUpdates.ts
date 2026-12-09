import { check, type Update } from '@tauri-apps/plugin-updater'
import { onMounted, onUnmounted, ref } from 'vue'

const firstCheckDelay = 15_000
const checkInterval = 4 * 60 * 60 * 1000

export function useAppUpdates(enabled: boolean) {
  const readyVersion = ref('')
  const installing = ref(false)
  const error = ref('')
  let downloaded: Update | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  let disposed = false

  async function findUpdate() {
    let candidate: Update | null = null
    try {
      candidate = await check({ timeout: 15_000 })
      if (!candidate || disposed) return
      await candidate.download()
      if (disposed) return
      downloaded = candidate
      readyVersion.value = candidate.version
    } catch {
      // Offline readers continue normally and retry at the next scheduled check.
    } finally {
      if (candidate && candidate !== downloaded) await candidate.close().catch(() => undefined)
      if (!disposed && !downloaded) timer = setTimeout(findUpdate, checkInterval)
    }
  }

  async function install() {
    if (!downloaded || installing.value) return
    installing.value = true
    error.value = ''
    try {
      await downloaded.install()
    } catch {
      error.value = "Couldn't install the update. Try again."
    } finally {
      installing.value = false
    }
  }

  onMounted(() => {
    if (enabled) timer = setTimeout(findUpdate, firstCheckDelay)
  })
  onUnmounted(() => {
    disposed = true
    clearTimeout(timer)
    if (downloaded && !installing.value) void downloaded.close().catch(() => undefined)
  })

  return { readyVersion, installing, error, install }
}
