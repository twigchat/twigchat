import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import LiveChat from './LiveChat.vue'
import { createConversation } from './conversation'
import { draftField } from './draftField.fixture'

test.each(['twitch', 'kick'] as const)(
  '%s send errors appear at the top and can be dismissed',
  async (platform) => {
    const room = createConversation(
      'pond',
      vi.fn(async () => ({ kind: 'rejected' as const, reason: 'Slow mode is active.' })),
    )
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: {
          kind: 'viewer',
          platform,
          viewerId: 'viewer',
          viewerLogin: 'pondkeeper',
          generation: 0,
        },
      },
    })
    await draftField(view).fill('hello pond')
    await view.get('button[aria-label="Send message"]').trigger('click')
    await flushPromises()

    expect(view.find('.compose-feedback').exists()).toBe(false)
    expect(view.get('main > .toast').text()).toContain('Slow mode is active.')
    await view.get('button[aria-label="Dismiss notification"]').trigger('click')
    expect(view.find('.toast').exists()).toBe(false)
    expect(room.draft).toBe('hello pond')
    await draftField(view).fill('')
    expect(view.find('.toast').exists()).toBe(false)
    await draftField(view).fill('hello pond')
    expect(view.find('.toast').exists()).toBe(false)
    await view.get('button[aria-label="Send message"]').trigger('click')
    await flushPromises()
    expect(view.get('main > .toast').text()).toContain('Slow mode is active.')
    view.unmount()
  },
)

test('a banned viewer keeps a read-only draft and sees the restriction in a dismissible toast', async () => {
  const room = createConversation('pond')
  room.editDraft('keep this draft')
  room.receive({ kind: 'banned' })
  const view = mount(LiveChat, { props: { conversation: room } })
  expect(draftField(view).text).toBe('keep this draft')
  expect(draftField(view).readOnly).toBe(true)
  expect(view.get('main > .toast').text()).toMatch(/banned/)
  await view.get('button[aria-label="Dismiss notification"]').trigger('click')
  expect(draftField(view).readOnly).toBe(true)
  view.unmount()
})
