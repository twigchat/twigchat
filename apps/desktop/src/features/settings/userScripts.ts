import { invoke } from '@tauri-apps/api/core'
import { computed, ref, shallowRef, type InjectionKey } from 'vue'

export interface UserScript {
  name: string
  enabled: boolean
  topLevelOnly: boolean
}

type Edit =
  | { kind: 'add'; name: string; source: string }
  | { kind: 'enable'; name: string; enabled: boolean }
  | { kind: 'remove'; name: string }

export const userScriptsKey: InjectionKey<ReturnType<typeof createUserScripts>> =
  Symbol('user scripts')

export function createUserScripts(desktop: boolean) {
  const saved = shallowRef<UserScript[] | undefined>(desktop ? undefined : [])
  const busy = ref(false)
  const error = ref('')
  const revision = ref(0)
  const hasEnabledFrameScripts = computed(
    () => saved.value?.some((script) => script.enabled && !script.topLevelOnly) ?? false,
  )

  async function load() {
    if (busy.value || saved.value) return
    busy.value = true
    error.value = ''
    try {
      saved.value = await invoke<UserScript[]>('get_user_scripts')
    } catch {
      error.value = "Couldn't read the user scripts on this PC."
    } finally {
      busy.value = false
    }
  }

  async function edit(change: Edit) {
    if (busy.value || !saved.value) return false
    busy.value = true
    error.value = ''
    try {
      if (desktop) saved.value = await invoke<UserScript[]>('edit_user_scripts', { edit: change })
      else if (change.kind === 'add') {
        if (saved.value.some((script) => script.name === change.name))
          throw new Error('A script with that name already exists.')
        saved.value = [...saved.value, { name: change.name, enabled: true, topLevelOnly: false }]
      } else if (change.kind === 'remove') {
        saved.value = saved.value.filter((script) => script.name !== change.name)
      } else {
        saved.value = saved.value.map((script) =>
          script.name === change.name ? { ...script, enabled: change.enabled } : script,
        )
      }
      revision.value++
      return true
    } catch (reason) {
      error.value =
        typeof reason === 'string'
          ? reason
          : reason instanceof Error
            ? reason.message
            : "Couldn't save the user scripts."
      return false
    } finally {
      busy.value = false
    }
  }

  return { saved, busy, error, hasEnabledFrameScripts, revision, load, edit }
}
