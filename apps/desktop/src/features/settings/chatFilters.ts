import { invoke } from '@tauri-apps/api/core'
import { computed, type InjectionKey } from 'vue'
import { workspaceSetting } from './workspaceSetting'
import { emptyFilters, messageVisibility, type ChatFilters } from '../chat/messageVisibility'

export const chatFiltersKey: InjectionKey<ReturnType<typeof createChatFilters>> =
  Symbol('chat filters')

export function createChatFilters(
  desktop: boolean,
  viewer: () => { id: string; login: string } | null | undefined,
) {
  const settings = workspaceSetting(
    desktop,
    emptyFilters,
    'chat filters',
    () => invoke<ChatFilters>('get_chat_filters'),
    (filters) => invoke('save_chat_filters', { filters }),
  )
  const visible = computed(() => messageVisibility(settings.saved.value ?? emptyFilters, viewer()))

  return { ...settings, visible }
}
