import { mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import { defineComponent, h, nextTick, ref, shallowRef } from 'vue'
import type { ChatLine } from './conversation'
import { useChatPresentation, useMessagePaint } from './useChatPresentation'
import { chatSettingsKey, createChatSettings, defaultSettings } from '../settings/chatSettings'
import { defaultMessageQueueDelayMs } from '../settings/chatTiming'

test('arrivals and decoded artwork share one display window and leave no idle timer', async () => {
  vi.useFakeTimers()
  const rows = shallowRef<ChatLine[]>([])
  const photo = ref(false)
  let decoded!: () => void
  const Identity = defineComponent({
    setup() {
      const paint = useMessagePaint()
      decoded = () =>
        paint(() => {
          photo.value = true
        })
      return () => h('span', photo.value ? 'avatar' : '')
    },
  })
  const view = mount(
    defineComponent({
      setup() {
        const displayed = useChatPresentation().track(
          () => rows.value,
          () => 'pond',
        )
        return () =>
          h('div', [h('p', displayed.value.map((line) => line.id).join(' ')), h(Identity)])
      },
    }),
  )
  function arrive(id: string) {
    rows.value = [
      ...rows.value,
      { id, senderId: '1', senderName: 'Fern', timestamp: '2026-11-30T12:00:00Z', text: id },
    ]
  }
  try {
    arrive('a')
    await nextTick()
    expect(view.get('p').text()).toBe('a')
    await vi.advanceTimersByTimeAsync(35)
    arrive('b')
    await nextTick()
    await vi.advanceTimersByTimeAsync(63)
    decoded()
    arrive('c')
    await nextTick()
    await vi.advanceTimersByTimeAsync(defaultMessageQueueDelayMs - 99)
    expect(view.text()).toBe('a')
    expect(vi.getTimerCount()).toBe(1)
    await vi.advanceTimersByTimeAsync(1)
    expect(view.text()).toBe('a b cavatar')
    expect(vi.getTimerCount()).toBe(0)
    arrive('d')
    await nextTick()
    expect(view.get('p').text()).toBe('a b c')
  } finally {
    view.unmount()
    expect(vi.getTimerCount()).toBe(0)
    vi.useRealTimers()
  }
})

test('changing the queue delay reschedules pending rows and zero shows arrivals immediately', async () => {
  vi.useFakeTimers()
  const rows = shallowRef<ChatLine[]>([])
  const settings = createChatSettings(false)
  const setDelay = (ms: number) =>
    (settings.saved.value = { ...defaultSettings, messageQueueDelayMs: ms })
  setDelay(80)
  const view = mount(
    defineComponent({
      setup() {
        const displayed = useChatPresentation().track(
          () => rows.value,
          () => 'pond',
        )
        return () => h('p', displayed.value.map((line) => line.id).join(' '))
      },
    }),
    { global: { provide: { [chatSettingsKey]: settings } } },
  )
  const arrive = async (id: string) => {
    rows.value = [...rows.value, { id, senderId: '1', senderName: 'Fern', timestamp: '', text: id }]
    await nextTick()
  }

  try {
    await arrive('a')
    await arrive('b')
    await vi.advanceTimersByTimeAsync(79)
    expect(view.text()).toBe('a')
    setDelay(120)
    await nextTick()
    await vi.advanceTimersByTimeAsync(40)
    expect(view.text()).toBe('a')
    await vi.advanceTimersByTimeAsync(1)
    expect(view.text()).toBe('a b')
    await arrive('c')
    setDelay(0)
    await nextTick()
    expect(view.text()).toBe('a b c')
    await arrive('d')
    expect(view.text()).toBe('a b c d')
    expect(vi.getTimerCount()).toBe(0)
  } finally {
    view.unmount()
    vi.useRealTimers()
  }
})
