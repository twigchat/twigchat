import { onScopeDispose, ref } from 'vue'
import type { Conversation } from './conversation'

// Let a click or key tap finish before treating the press as a hold.
const holdDelayMs = 450
type PreparedSend = NonNullable<ReturnType<Conversation['prepareSend']>>

export function useHoldToSend(prepare: () => PreparedSend | undefined, interval: () => number) {
  const holding = ref(false)
  let active: AbortController | undefined
  let timer: number | undefined
  let clickAction: PreparedSend | undefined

  function cancel() {
    window.clearTimeout(timer)
    active?.abort()
    active = undefined
    holding.value = false
    clickAction = undefined
  }

  function start(target: EventTarget) {
    if (active) return

    const send = prepare()
    if (!send) return

    const controller = new AbortController()
    active = controller
    const { signal } = controller
    clickAction = undefined

    // Only the gesture that scheduled a send may schedule its successor.
    const repeat = async () => {
      holding.value = true
      const keepRepeating = await send('repeat')
      if (signal.aborted) return

      if (keepRepeating) timer = window.setTimeout(repeat, interval())
      else cancel()
    }

    timer = window.setTimeout(repeat, holdDelayMs)
    window.addEventListener('blur', cancel, { signal })
    document.addEventListener(
      'visibilitychange',
      () => {
        if (document.hidden) cancel()
      },
      { signal },
    )
    target.addEventListener('blur', cancel, { signal })

    return {
      signal,
      release() {
        const tapped = !holding.value
        cancel()

        return tapped ? send : undefined
      },
    }
  }

  function pointerDown(event: PointerEvent) {
    if (!event.isPrimary || event.button !== 0 || !event.currentTarget) return

    const press = start(event.currentTarget)
    if (!press) return

    const { signal } = press
    event.currentTarget.addEventListener('pointerleave', cancel, { signal })
    window.addEventListener(
      'pointercancel',
      (up) => {
        if (up.pointerId === event.pointerId) cancel()
      },
      { signal },
    )
    window.addEventListener(
      'pointerup',
      (up) => {
        if (up.pointerId === event.pointerId) clickAction = press.release()
      },
      { signal, capture: true },
    )
  }

  function keyDown(event: KeyboardEvent) {
    if (
      !event.ctrlKey ||
      event.key !== 'Enter' ||
      event.altKey ||
      event.shiftKey ||
      event.metaKey ||
      event.isComposing ||
      event.keyCode === 229
    )
      return
    if (
      !(event.target instanceof HTMLElement) ||
      !event.target.matches('[contenteditable], button.send')
    )
      return

    event.preventDefault()
    event.stopPropagation()
    if (event.repeat) return

    const press = start(event.target)
    if (!press) return

    window.addEventListener(
      'keyup',
      (up) => {
        if (up.key === 'Enter' || up.key === 'Control') void press.release()?.('keep-draft')
      },
      { signal: press.signal, capture: true },
    )
  }

  function click(event: MouseEvent) {
    const send = event.detail === 0 ? prepare() : clickAction
    clickAction = undefined
    if (!active) void send?.('once')
  }

  onScopeDispose(cancel)
  return { holding, pointerDown, keyDown, click, cancel }
}
