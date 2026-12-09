import { flushPromises, mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import { h } from 'vue'
import DialogRegion from '../../ui/DialogRegion.vue'
import LiveChat from './LiveChat.vue'
import { createConversation } from './conversation'
import { draftField } from './draftField.fixture'

test.each(['click', 'Enter', 'Ctrl+Enter'])(
  '/me something reaches Twitch through %s',
  async (gesture) => {
    const send = vi.fn(async () => ({
      kind: 'accepted' as const,
      id: 'action',
      senderId: 'viewer',
      senderName: 'PondKeeper',
      text: 'something',
    }))
    const room = createConversation('pond', send)
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, { props: { conversation: room } })
    await draftField(view).fill('/me something')

    if (gesture === 'click') await view.get('button[aria-label="Send message"]').trigger('click')
    else {
      await view.get('[role="textbox"]').trigger('keydown', {
        key: 'Enter',
        ctrlKey: gesture === 'Ctrl+Enter',
      })
      if (gesture === 'Ctrl+Enter')
        window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter' }))
    }
    await flushPromises()

    expect(send).toHaveBeenCalledWith(
      '/me something',
      undefined,
      gesture === 'Ctrl+Enter' ? 'keep-draft' : 'once',
    )
    expect(room.draft).toBe(gesture === 'Ctrl+Enter' ? '/me something' : '')
    expect(room.messages[0]?.text).toBe('something')
    view.unmount()
  },
)

test('/me restores the exact draft when Twitch rejects it', async () => {
  const send = vi.fn(async () => ({
    kind: 'rejected' as const,
    reason: 'Channel is in slow mode.',
  }))
  const room = createConversation('pond', send)
  room.receive({ kind: 'joined' })
  const view = mount(LiveChat, { props: { conversation: room } })
  await draftField(view).fill('/me  waves 🐸 ')
  await view.get('button[aria-label="Send message"]').trigger('click')
  await flushPromises()

  expect(room.draft).toBe('/me  waves 🐸 ')
  expect(view.get('[role="status"]').text()).toBe('Channel is in slow mode.')
  view.unmount()
})

test.each([
  '/me',
  '/me   ',
  '/meow hello',
  '/ban pond_guest',
  '/mods',
  '/vips',
  '/user',
  '/user a b',
])('%s stays in the composer without posting to Twitch', async (text) => {
  const send = vi.fn()
  const room = createConversation('pond', send)
  room.receive({ kind: 'joined' })
  const view = mount(LiveChat, { props: { conversation: room } })
  await draftField(view).fill(text)
  await view.get('button[aria-label="Send message"]').trigger('click')
  expect(send).not.toHaveBeenCalled()
  expect(room.draft).toBe(text)
  view.unmount()
})

test.each(['/me something', '/help', '/user pond_guest', '/w pond_guest', '/color green'])(
  'Kick keeps %s private in the composer and explains the platform limitation',
  async (text) => {
    const send = vi.fn()
    const room = createConversation('pond', send)
    room.receive({ kind: 'joined' })
    const view = mount(LiveChat, {
      props: {
        conversation: room,
        access: {
          kind: 'viewer',
          platform: 'kick',
          viewerId: 'viewer',
          viewerLogin: 'pondkeeper',
          generation: 0,
        },
      },
    })
    await draftField(view).fill(text)
    await view.get('button[aria-label="Send message"]').trigger('click')
    expect(send).not.toHaveBeenCalled()
    expect(room.draft).toBe(text)
    expect(view.get('[role="status"]').text()).toBe(
      'Kick slash commands are unavailable in Twigchat.',
    )
    view.unmount()
  },
)

test('/user opens the existing profile popup without posting to chat', async () => {
  const send = vi.fn()
  const room = createConversation('pond', send)
  room.receive({ kind: 'joined' })
  const view = mount(DialogRegion, {
    slots: { default: () => h(LiveChat, { conversation: room }) },
  })
  await draftField(view).fill('/user @pond_guest')
  await view.get('button[aria-label="Send message"]').trigger('click')
  await flushPromises()

  expect(view.get('[role="dialog"]').text()).toContain('pond_guest')
  expect(room.draft).toBe('')
  expect(send).not.toHaveBeenCalled()
  view.unmount()
})

test('/help lists supported commands without posting to chat', async () => {
  const send = vi.fn()
  const room = createConversation('pond', send)
  room.receive({ kind: 'joined' })
  const view = mount(LiveChat, { props: { conversation: room } })
  await draftField(view).fill('/help')
  await view.get('button[aria-label="Send message"]').trigger('click')

  expect(view.get('[role="status"]').text()).toContain('/me')
  expect(view.get('[role="status"]').text()).toContain('/user')
  expect(send).not.toHaveBeenCalled()
  view.unmount()
})
