import type { ChannelPreference } from '../features/home/useJoinedChannels'
import type { StreamLink } from '../features/streams/streamSource'

export interface ChannelMenuProps {
  login: string
  whisper?: boolean
  preview: boolean
  playing: boolean
  x: number
  y: number
  unread: boolean
  localSlowMode: boolean
  keepConnection: boolean
  mentionSoundsMuted: boolean
  goLiveMuted: boolean
  categoryChangeNotifications: boolean
  streamLinks?: StreamLink[]
}

export type ChannelMenuAction =
  | { type: 'play'; url?: string }
  | { type: 'togglePreference'; preference: ChannelPreference }
  | { type: 'close'; restoreFocus: boolean }
  | { type: 'mark' | 'leave' | 'stop' | 'manageLinks' }
