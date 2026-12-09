import {
  inject,
  nextTick,
  onScopeDispose,
  provide,
  shallowRef,
  watch,
  type InjectionKey,
} from 'vue'
import type { ChatLine } from './conversation'
import { useSavedChatSettings } from '../settings/chatSettings'
import { defaultMessageQueueDelayMs } from '../settings/chatTiming'

type Paint = () => void
const batchKey: InjectionKey<(paint: Paint) => void> = Symbol('chat presentation')

export function useChatPresentation() {
  const settings = useSavedChatSettings()
  const queueDelay = () => settings.value.messageQueueDelayMs ?? defaultMessageQueueDelayMs
  const pending = new Set<Paint>()
  let delay = queueDelay()
  let timer: ReturnType<typeof setTimeout> | undefined
  let lastPaint = -Infinity
  let flushing = false

  function flush() {
    timer = undefined
    lastPaint = performance.now()
    flushing = true
    for (const paint of pending) paint()
    pending.clear()
    // Newly mounted rows with cached artwork can join this same Vue DOM update.
    void nextTick(() => {
      flushing = false
    })
  }

  function scheduleFlush() {
    const remaining = delay - (performance.now() - lastPaint)
    if (remaining <= 0) flush()
    else timer = setTimeout(flush, Math.ceil(remaining))
  }

  function schedule(paint: Paint) {
    if (flushing) return paint()
    pending.add(paint)
    if (timer === undefined) scheduleFlush()
  }

  watch(queueDelay, (ms) => {
    delay = ms
    if (timer === undefined) return

    clearTimeout(timer)
    timer = undefined
    scheduleFlush()
  })

  provide(batchKey, schedule)
  onScopeDispose(() => {
    clearTimeout(timer)
    pending.clear()
  })

  function track(read: () => readonly ChatLine[], context: () => unknown) {
    const displayed = shallowRef(read())
    const publish = () => {
      displayed.value = read()
    }
    watch(read, () => schedule(publish))
    // Navigating to another chat or opening a thread is a direct user action.
    watch(context, publish, { flush: 'sync' })
    return displayed
  }

  return { track }
}

export function useMessagePaint() {
  return inject(batchKey, (paint: Paint) => paint())
}
