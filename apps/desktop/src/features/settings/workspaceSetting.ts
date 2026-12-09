import { ref, shallowRef } from 'vue'

export function workspaceSetting<T extends object>(
  desktop: boolean,
  defaults: T,
  label: string,
  read: () => Promise<T>,
  write: (value: T) => Promise<void>,
) {
  const saved = shallowRef<T | undefined>(desktop ? undefined : defaults)
  const busy = ref(false)
  const error = ref('')

  async function load() {
    if (saved.value || busy.value) return

    busy.value = true
    error.value = ''
    try {
      saved.value = await read()
    } catch {
      error.value = `Couldn't read ${label} on this PC.`
    } finally {
      busy.value = false
    }
  }

  async function save(value: T) {
    if (!saved.value || busy.value) return false

    busy.value = true
    error.value = ''
    try {
      if (desktop) await write(value)
      saved.value = value

      return true
    } catch {
      error.value = `Couldn't save ${label}. Try again.`

      return false
    } finally {
      busy.value = false
    }
  }

  return { saved, busy, error, load, save }
}
