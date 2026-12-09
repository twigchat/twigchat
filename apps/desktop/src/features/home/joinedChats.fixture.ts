import { Channel, invoke } from '@tauri-apps/api/core'
import { mount } from '@vue/test-utils'
import { vi } from 'vitest'
import App from '../../App.vue'
import type { AccountStatus } from '../account/useTwitchAccount'
import type { ChatUpdate, SendOutcome } from '../chat/conversation'
import type { JoinedChannel } from './useJoinedChannels'

vi.mock('@tauri-apps/api/core', () => ({
  isTauri: () => true,
  invoke: vi.fn(),
  Channel: class {
    constructor(readonly onmessage: (event: unknown) => void) {}
  },
}))

export const invokeCommand = vi.mocked(invoke)

export const pond: JoinedChannel = {
  id: '51',
  login: 'pond',
  displayName: 'Pond',
  avatarUrl: '',
  membershipId: 'first-pond',
  keepConnection: true,
}
const fern: JoinedChannel = {
  id: '72',
  login: 'fern',
  displayName: 'Fern',
  avatarUrl: '',
  membershipId: 'first-fern',
  keepConnection: true,
}
export const timestamp = '2026-11-28T18:15:55Z'
export const viewer = { id: '9', login: 'me' }

export function message(
  id: string,
  text: string,
  senderId = '1',
): Extract<ChatUpdate, { kind: 'message' }> {
  return { kind: 'message', id, senderId, senderName: 'River', text, timestamp }
}

interface DesktopOptions {
  channels?: JoinedChannel[]
  deniedMembership?: string
  guest?: boolean
  emotes?: (id?: string) => unknown
  personalEmotes?: (viewerId: string) => unknown
  betterTtv?: (id?: string) => unknown
  frankerFaceZ?: (id?: string) => unknown
  lookup?: (id?: string) => unknown
  readSet?: (id: string) => unknown
}

export function openDesktop({
  channels = [pond, fern],
  deniedMembership,
  guest,
  emotes,
  personalEmotes,
  betterTtv,
  frankerFaceZ,
  lookup,
  readSet,
}: DesktopOptions = {}) {
  let saved = [...channels]
  const feeds = new Map<string, (update: ChatUpdate) => void>()
  const selections = new Map<string, string>()
  const receipts: Array<(outcome: SendOutcome) => void> = []
  let automaticJoins = true
  let account!: Channel<AccountStatus & { generation: number }>
  invokeCommand.mockReset().mockImplementation(async (command, args) => {
    if (command === 'get_chat_appearance')
      return { layout: 'stacked', showAvatars: false, repeatIntervalMs: 1500 }
    if (command === 'list_joined_channels') return [...saved]
    if (!args) return
    if (command === 'get_personal_seven_tv_emotes' && 'viewerId' in args)
      return personalEmotes?.(String(args.viewerId)) ?? {}

    if (command === 'set_channel_preference' && 'preference' in args) {
      saved = saved.map((room) =>
        room.membershipId === args.membershipId
          ? { ...room, [String(args.preference)]: args.enabled }
          : room,
      )
    }

    if (command === 'observe_account' && 'onChange' in args && args.onChange instanceof Channel) {
      account = args.onChange
      account.onmessage(
        guest
          ? { kind: 'signed-out', generation: 0 }
          : { kind: 'signed-in', viewer, generation: 0 },
      )
    }

    if (
      command === 'get_seven_tv_emotes' ||
      command === 'get_better_ttv_emotes' ||
      command === 'get_franker_face_z_emotes'
    ) {
      const id =
        'broadcasterId' in args && typeof args.broadcasterId === 'string'
          ? args.broadcasterId
          : undefined

      if (command === 'get_better_ttv_emotes') return (await betterTtv?.(id)) ?? {}
      if (command === 'get_franker_face_z_emotes') return (await frankerFaceZ?.(id)) ?? {}
      if (lookup) return lookup(id)

      return { kind: 'ready', setId: id ?? 'global', emotes: (await emotes?.(id)) ?? {} }
    }
    if (command === 'get_seven_tv_set' && 'setId' in args) return readSet?.(String(args.setId))

    if (
      (command === 'open_channel' || command === 'open_guest_channel') &&
      'onUpdate' in args &&
      args.onUpdate instanceof Channel
    ) {
      const login = String(args.login)
      const onUpdate = args.onUpdate
      let channel = saved.find((item) => item.login === login)
      const publish = (update: ChatUpdate) => onUpdate.onmessage({ channel: login, update })

      if (!channel && login === pond.login) {
        channel = { ...pond, membershipId: 'rejoined-pond' }
        saved.push(channel)
      }
      if (!channel) throw new Error('Unknown channel')

      feeds.set(login, publish)
      selections.set(login, String(args.selection))
      onUpdate.onmessage({ channel: login, update: { kind: 'channel-resolved', channel } })
      if (automaticJoins)
        publish({ kind: channel.membershipId === deniedMembership ? 'inaccessible' : 'joined' })
    }

    if (command === 'leave_channel' && 'membershipId' in args) {
      saved = saved.filter((item) => item.membershipId !== args.membershipId)

      return true
    }

    if (command === 'send_chat_message') {
      return new Promise<SendOutcome>((resolve) => receipts.push(resolve))
    }
  })

  const app = mount(App)
  const open = (login: string) => app.get(`nav [aria-label="Open ${login} chat"]`).trigger('click')

  function feed(login: string) {
    const publish = feeds.get(login)

    if (!publish) throw new Error(`Missing reader for ${login}`)

    return publish
  }

  const changeAccount = (status: AccountStatus & { generation?: number }) =>
    account.onmessage({ generation: 0, ...status })
  const sends = () => invokeCommand.mock.calls.filter(([name]) => name === 'send_chat_message')
  function deferJoins() {
    automaticJoins = false
  }

  return { app, open, feed, selections, receipts, sends, changeAccount, deferJoins }
}
