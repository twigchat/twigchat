import { invoke } from '@tauri-apps/api/core'
import { computed, inject, type InjectionKey } from 'vue'
import { defaultMessageQueueDelayMs } from './chatTiming'
import { workspaceSetting } from './workspaceSetting'

export interface ChatAppearance {
  layout: 'stacked' | 'inline'
  showAvatars: boolean
  moderatorBadgesOnly: boolean
  fontSizePercent?: number
  emoteSizePercent?: number
}

interface ChatSettings extends ChatAppearance {
  fontSizePercent: number
  emoteSizePercent: number
  loadRecentChatHistory: boolean
  repeatIntervalMs: number
  messageQueueDelayMs: number
}

export const defaultSettings: ChatSettings = {
  layout: 'stacked',
  showAvatars: true,
  moderatorBadgesOnly: false,
  fontSizePercent: 100,
  emoteSizePercent: 100,
  loadRecentChatHistory: false,
  repeatIntervalMs: 1500,
  messageQueueDelayMs: defaultMessageQueueDelayMs,
}
export const chatSettingsKey: InjectionKey<ReturnType<typeof createChatSettings>> =
  Symbol('chat settings')

export function chatScales(appearance: ChatAppearance) {
  return {
    '--chat-font-scale': (appearance.fontSizePercent ?? defaultSettings.fontSizePercent) / 100,
    '--chat-emote-scale': (appearance.emoteSizePercent ?? defaultSettings.emoteSizePercent) / 100,
  }
}

export function useSavedChatSettings() {
  const settings = inject(chatSettingsKey, undefined)

  return computed(() => settings?.saved.value ?? defaultSettings)
}

export function createChatSettings(desktop: boolean) {
  return workspaceSetting(
    desktop,
    defaultSettings,
    'chat settings',
    () => invoke<ChatSettings>('get_chat_appearance'),
    (appearance) => invoke('save_chat_appearance', { appearance }),
  )
}
