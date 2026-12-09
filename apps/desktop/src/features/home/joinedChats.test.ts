import { draftField } from '../chat/draftField.fixture'
import { flushPromises } from '@vue/test-utils'
import { expect, test } from 'vitest'
import { invokeCommand, message, openDesktop, pond, timestamp } from './joinedChats.fixture'

test('only newly received messages mark their own chat unread', async () => {
  const { app, open, feed } = openDesktop()
  const entry = (login: string) => app.get(`nav [aria-label="Open ${login} chat"]`)
  const unread = (login: string) => entry(login).attributes('aria-description')

  try {
    await flushPromises()
    const a = feed('pond')
    const b = feed('fern')
    const first = message('one', 'on Home')
    a(first)
    await flushPromises()
    expect(unread('pond')).toBe('Unread messages.')
    expect(entry('pond').find('.unread').exists()).toBe(true)
    expect(unread('fern')).toBeUndefined()

    await open('pond')
    expect(unread('pond')).toBeUndefined()
    expect(entry('pond').attributes('aria-current')).toBe('page')
    a(message('two', 'following latest'))
    b(message('three', 'in another chat'))
    await flushPromises()
    expect(unread('pond')).toBeUndefined()
    expect(unread('fern')).toBe('Unread messages.')

    await app.get('nav [aria-label="Open Account"]').trigger('click')
    a(first)
    a({ kind: 'delete', id: 'two', eventId: 'deleted' })
    a({ kind: 'delete', id: 'missing', eventId: 'never-displayed' })
    a(message('missing', 'removed before delivery'))
    await flushPromises()
    expect(unread('pond')).toBeUndefined()
    a(message('four', 'while on Account'))
    await flushPromises()
    expect(unread('pond')).toBe('Unread messages.')
    await open('fern')
    expect(unread('fern')).toBeUndefined()
    expect(unread('pond')).toBe('Unread messages.')
  } finally {
    app.unmount()
  }
})

test('signed-in rooms receive moderation and chat while another view is open', async () => {
  const { app, open, feed, selections } = openDesktop()

  try {
    await flushPromises()
    const a = feed('pond')
    const b = feed('fern')
    expect(
      invokeCommand.mock.calls.filter(([command]) => command === 'list_joined_channels'),
    ).toHaveLength(1)

    await open('pond')
    await draftField(app).fill('draft for pond')
    await open('fern')
    await app.get('nav [aria-label="Open Account"]').trigger('click')
    a(message('a', 'across the pond'))
    b(message('b', 'under the fern'))
    a({ kind: 'delete', id: 'a', eventId: 'delete-a' })
    a({ kind: 'delete', id: 'missing', eventId: 'unseen' })
    a(message('a', 'across the pond'))
    await open('pond')

    const deleted = app.get('[data-message-id="a"]')
    expect(deleted.attributes('aria-description')).toBe('Deleted message')
    expect(deleted.text()).toContain('River')
    expect(deleted.text()).toContain('across the pond')
    expect(app.findAll('[data-message-id]')).toHaveLength(1)
    expect(draftField(app).text).toBe('draft for pond')
    await app.get('[aria-label="Send message"]').trigger('click')
    expect(invokeCommand).toHaveBeenCalledWith('send_chat_message', {
      selection: selections.get('pond'),
      text: 'draft for pond',
    })

    await open('fern')
    a(message('a2', 'other sender', '2'))
    a({ kind: 'clear-sender', senderId: '1', eventId: 'sender-null', timestamp })
    expect(app.get('[data-message-id="b"]').text()).toContain('under the fern')
    await open('pond')
    expect(app.get('[data-message-id="a"]').classes()).toContain('deleted')
    expect(app.get('[data-message-id="a2"]').text()).toContain('other sender')

    await app.get('nav [aria-label="Open Home"]').trigger('click')
    a({ kind: 'clear', eventId: 'clear-a', timestamp })
    await open('pond')
    expect(app.findAll('[data-message-id]')).toHaveLength(0)
    await open('fern')
    expect(app.get('[data-message-id="b"]').text()).toContain('under the fern')
    expect(invokeCommand.mock.calls.filter(([command]) => command === 'open_channel')).toHaveLength(
      2,
    )
    expect(invokeCommand).not.toHaveBeenCalledWith('close_channel', expect.anything())
  } finally {
    app.unmount()
  }
})

test('a denied room can be left and rejoined while its neighbor keeps its reader', async () => {
  const { app, open, feed, selections } = openDesktop({ deniedMembership: pond.membershipId })

  try {
    await flushPromises()
    const retired = feed('pond')
    const retiredSelection = selections.get('pond')
    const neighbor = feed('fern')

    await open('pond')
    expect(app.text()).toContain("This channel's chat is inaccessible.")
    await draftField(app).fill('discard on leave')
    await open('fern')
    await app.get('nav [aria-label="Open pond chat"]').trigger('contextmenu')
    await app.get('[role="menu"] .leave-channel').trigger('click')
    await flushPromises()

    neighbor(message('still-here', 'after Leave'))
    await flushPromises()
    expect(app.get('[data-message-id="still-here"]').text()).toContain('after Leave')
    expect(app.find('[aria-label="Open pond chat"]').exists()).toBe(false)
    expect(invokeCommand).toHaveBeenCalledWith('close_channel', { selection: retiredSelection })

    await app.get('nav [aria-label="Open Home"]').trigger('click')
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue(pond.login)
    await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
    await flushPromises()
    const replacement = feed('pond')
    replacement(message('new', 'fresh chat'))
    retired({ kind: 'delete', id: 'new', eventId: 'stale-deletion' })
    retired({ kind: 'banned' })
    retired(message('stale', 'old room'))
    neighbor(message('uninterrupted', 'also during rejoin'))
    await flushPromises()

    expect(draftField(app).text).toBe('')
    expect(app.get('[data-message-id="new"]').attributes('aria-description')).toBeUndefined()
    expect(app.find('[data-message-id="stale"]').exists()).toBe(false)
    expect(app.find('main [role="status"]').exists()).toBe(false)
    expect(selections.get('pond')).not.toBe(retiredSelection)
    await open('fern')
    expect(app.get('[data-message-id="uninterrupted"]').text()).toContain('also during rejoin')
    expect(app.findAll('[data-message-id]')).toHaveLength(2)
    expect(invokeCommand.mock.calls.filter(([command]) => command === 'open_channel')).toHaveLength(
      3,
    )
    expect(
      invokeCommand.mock.calls.filter(([command]) => command === 'close_channel'),
    ).toHaveLength(1)
  } finally {
    app.unmount()
  }
})

test('an exact lookup that finds a joined channel keeps the live reader and sender', async () => {
  const { app, open, feed, selections } = openDesktop()

  try {
    await flushPromises()
    const original = feed('pond')
    const originalSelection = selections.get('pond')
    await open('pond')
    await draftField(app).fill('saved draft')
    await app.get('nav [aria-label="Open Home"]').trigger('click')
    await app.get('button[aria-label="Search chats"]').trigger('click')
    await app.get('[aria-label="Search chats"][role="dialog"] input').setValue('PoNd')
    await app.get('[aria-label="Search chats"][role="dialog"] form').trigger('submit')
    await flushPromises()

    const lookup = selections.get('pond')
    expect(lookup).not.toBe(originalSelection)
    expect(invokeCommand).toHaveBeenCalledWith('close_channel', { selection: lookup })
    expect(invokeCommand).not.toHaveBeenCalledWith('close_channel', {
      selection: originalSelection,
    })
    original(message('original', 'reader still connected'))
    feed('pond')(message('discarded', 'temporary reader'))
    await flushPromises()

    expect(app.get('[data-message-id="original"]').text()).toContain('reader still connected')
    expect(app.find('[data-message-id="discarded"]').exists()).toBe(false)
    await app.get('[aria-label="Send message"]').trigger('click')
    expect(invokeCommand).toHaveBeenCalledWith('send_chat_message', {
      selection: originalSelection,
      text: 'saved draft',
    })
  } finally {
    app.unmount()
  }
})
