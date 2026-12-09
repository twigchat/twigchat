import { invoke, isTauri } from '@tauri-apps/api/core'
import { computed, ref, shallowRef, watch } from 'vue'

interface SavedViewer {
  id: string
  login: string
}

export function useSavedTwitchAccounts(activeId: () => string | undefined) {
  const saved = shallowRef<SavedViewer[]>([])
  const busy = ref(false)
  const listError = ref('')
  const actionError = ref('')
  let revision = 0

  async function reload() {
    const request = ++revision
    listError.value = ''

    try {
      const viewers = await invoke<SavedViewer[]>('list_saved_accounts')

      if (request === revision) saved.value = viewers
    } catch {
      if (request === revision) listError.value = "Couldn't load saved Twitch accounts."
    }
  }

  if (isTauri()) watch(activeId, reload, { immediate: true })

  async function change(action: 'select' | 'remove', viewerId: string | null) {
    if (busy.value) return

    busy.value = true
    actionError.value = ''
    try {
      if (action === 'select') {
        await invoke('select_saved_account', { viewerId, expectedViewerId: activeId() ?? null })
      } else {
        await invoke('remove_inactive_account', { viewerId })
        await reload()
      }
    } catch (error) {
      actionError.value = typeof error === 'string' ? error : "Couldn't update the saved account."
      await reload()
    } finally {
      busy.value = false
    }
  }

  return {
    otherViewers: computed(() => saved.value.filter((viewer) => viewer.id !== activeId())),
    busy,
    listError,
    actionError,
    reload,
    select: (id: string | null) => change('select', id),
    remove: (id: string) => change('remove', id),
  }
}
