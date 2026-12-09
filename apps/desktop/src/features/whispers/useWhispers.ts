import { Channel, invoke } from '@tauri-apps/api/core'
import {
  computed,
  onScopeDispose,
  reactive,
  ref,
  shallowReactive,
  watch,
  type InjectionKey,
} from 'vue'
import type { ChannelAccess } from '../account/useTwitchAccount'
import type { ChatLine, ReadingPosition } from '../chat/conversation'
import { historyLimit } from '../chat/history'
import type { ChannelProfile } from '../home/useJoinedChannels'

type Viewer = Extract<ChannelAccess, { kind: 'viewer' }>

export const whisperActionsKey: InjectionKey<
  Pick<ReturnType<typeof useWhispers>, 'resolve' | 'open'>
> = Symbol('whisper actions')

export interface WhisperThread {
  id: string
  login: string
  name: string
  messages: ChatLine[]
  readingPosition: ReadingPosition
  unread: boolean
  received: boolean
  draft: string
  sending: boolean
  error: string
}

function append(thread: WhisperThread, line: ChatLine) {
  thread.messages = [...thread.messages.slice(1 - historyLimit), line]
}

export function useWhispers(viewer: () => Viewer | undefined, visible: () => boolean) {
  const threads = shallowReactive(new Map<string, WhisperThread>())
  const selected = ref('')
  const current = computed(() => threads.get(selected.value))
  const listenerError = ref('')
  let listening = 0

  function threadFor(id: string, login: string, name: string) {
    const existing = threads.get(id)
    if (existing) {
      existing.login = login
      existing.name = name || login
      return existing
    }

    const thread = reactive<WhisperThread>({
      id,
      login,
      name: name || login,
      messages: [],
      readingPosition: { rowsCleared: false },
      unread: false,
      received: false,
      draft: '',
      sending: false,
      error: '',
    })
    threads.set(id, thread)
    return thread
  }

  function listen() {
    const owner = viewer()
    const version = ++listening
    listenerError.value = ''
    if (!owner) return

    const onMessage = new Channel<ChatLine & { senderLogin: string }>((line) => {
      if (viewer() !== owner || version !== listening) return
      const thread = threadFor(line.senderId, line.senderLogin, line.senderName)
      if (thread.messages.some(({ id }) => id === line.id)) return

      append(thread, line)
      thread.received = true
      if (!visible() || selected.value !== thread.id) thread.unread = true
    })

    void invoke('observe_whispers', {
      viewerId: owner.viewerId,
      generation: owner.generation,
      onMessage,
    }).catch((error) => {
      if (viewer() === owner && version === listening)
        listenerError.value =
          typeof error === 'string' ? error : "Couldn't receive Twitch whispers."
    })
  }

  watch(
    viewer,
    () => {
      selected.value = ''
      threads.clear()
      listen()
    },
    { immediate: true, flush: 'sync' },
  )
  onScopeDispose(() => {
    listening++
  })

  async function resolve(login: string, signal?: AbortSignal) {
    const owner = viewer()
    if (!owner)
      throw 'Authorize your Twitch account again under Account → Twitch accounts to enable whispers.'

    const peer = await invoke<ChannelProfile>('resolve_whisper_recipient', {
      viewerId: owner.viewerId,
      generation: owner.generation,
      login,
    })
    if (signal?.aborted || viewer() !== owner) return

    return threadFor(peer.id, peer.login, peer.displayName)
  }

  function open(id: string) {
    const thread = threads.get(id)
    if (!thread) return

    selected.value = id
    thread.unread = false
  }

  function leave(id: string) {
    if (selected.value === id) selected.value = ''
    threads.delete(id)
  }

  async function send(thread: WhisperThread) {
    const owner = viewer()
    const text = thread.draft
    if (!owner || threads.get(thread.id) !== thread || thread.sending || !text.trim()) return
    if ([...text].length > (thread.received ? 10_000 : 500)) return

    thread.sending = true
    thread.error = ''
    thread.draft = ''
    let edited = false
    const stopWatching = watch(
      () => thread.draft,
      () => {
        edited = true
      },
      { flush: 'sync' },
    )
    try {
      await invoke('send_whisper', {
        viewerId: owner.viewerId,
        generation: owner.generation,
        recipientId: thread.id,
        text,
      })
      if (viewer() !== owner || threads.get(thread.id) !== thread) return

      append(thread, {
        id: crypto.randomUUID(),
        senderId: owner.viewerId,
        senderName: owner.viewerLogin,
        text,
        timestamp: new Date().toISOString(),
      })
    } catch (error) {
      if (!edited) thread.draft = text
      thread.error =
        typeof error === 'string'
          ? error
          : "Couldn't confirm this whisper. Check before sending again."
    } finally {
      stopWatching()
      thread.sending = false
    }
  }

  return { threads, current, listenerError, listen, resolve, open, leave, send }
}
