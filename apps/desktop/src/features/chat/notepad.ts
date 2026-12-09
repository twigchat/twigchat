import { invoke } from '@tauri-apps/api/core'
import { ref, type InjectionKey } from 'vue'

type Notes = Record<string, string>

export const notepadKey: InjectionKey<ReturnType<typeof createNotepad>> = Symbol('notepad')

export function createNotepad(desktop: boolean) {
  const notes = ref<Notes>(
    desktop ? {} : { '!hello': 'Hey chat!', '!gg': 'Good game, see you next time.' },
  )
  const busy = ref(false)
  const error = ref('')
  const loaded = ref(!desktop)

  async function load() {
    if (loaded.value || busy.value) return

    busy.value = true
    error.value = ''
    try {
      notes.value = await invoke<Notes>('get_notepad')
      loaded.value = true
    } catch {
      error.value = "Couldn't read the Notepad on this PC."
    } finally {
      busy.value = false
    }
  }

  async function edit(command: string, text?: string) {
    if (!loaded.value || busy.value) return false

    busy.value = true
    error.value = ''
    try {
      if (desktop) notes.value = await invoke<Notes>('edit_notepad', { command, text })
      else if (text === undefined) delete notes.value[command]
      else notes.value[command] = text

      return true
    } catch {
      error.value = "Couldn't save the Notepad on this PC. Try again."
      return false
    } finally {
      busy.value = false
    }
  }

  return { notes, loaded, busy, error, load, edit }
}
