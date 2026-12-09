import { flushPromises } from '@vue/test-utils'
import { expect, test } from 'vitest'
import { draftField } from '../chat/draftField.fixture'
import { settleChat } from '../chat/settleChat.fixture'
import { invokeCommand, message, openDesktop, pond } from './joinedChats.fixture'

test.each([false, true])('saved chats connect on demand (guest = %s)', async (guest) => {
  const channels = Array.from({ length: 250 }, (_, i) => ({
    id: String(1000 + i),
    login: 'room' + i,
    displayName: 'Room ' + i,
    membershipId: 'saved-' + i,
    avatarUrl: '',
  }))
  const { app, open, feed, selections } = openDesktop({ channels, guest })
  const connections = () =>
    invokeCommand.mock.calls.filter(
      ([name]) => name === (guest ? 'open_guest_channel' : 'open_channel'),
    )
  const home = () => app.get('[aria-label="Open Home"]').trigger('click')

  try {
    await flushPromises()
    expect(app.findAll('nav [aria-label$=" chat"]')).toHaveLength(250)
    expect(connections()).toHaveLength(0)
    expect(invokeCommand).not.toHaveBeenCalledWith('get_seven_tv_emotes', expect.anything())
    await open('room0')
    const retired = feed('room0')
    const selection = selections.get('room0')
    await draftField(app).fill('remember this')
    retired(message('read', 'already received'))
    await open('room1')
    expect(connections()).toHaveLength(2)
    expect(invokeCommand).toHaveBeenCalledWith('close_channel', { selection })
    retired(message('missed', '@me are you there?'))
    expect(invokeCommand).not.toHaveBeenCalledWith('play_mention_sound')
    await app.get('nav [aria-label="Open room0 chat"]').trigger('contextmenu')
    const checks = app.findAll('[role="menuitemcheckbox"]')
    expect(checks.slice(0, 2).map((button) => button.text())).toEqual([
      'Keep connection',
      'Mention sounds',
    ])
    expect(checks[0].attributes('aria-checked')).toBe('false')
    await checks[0].trigger('click')
    await flushPromises()
    expect(connections()).toHaveLength(3)
    feed('room0')(message('kept', '@me hello'))
    await home()
    await open('room0')
    expect(connections()).toHaveLength(3)
    expect(draftField(app).text).toBe('remember this')
    expect(app.find('[data-message-id="read"]').exists()).toBe(true)
    expect(app.find('[data-message-id="missed"]').exists()).toBe(false)
    expect(app.find('[data-message-id="kept"]').exists()).toBe(true)
    await home()
    await app.get('nav [aria-label="Open room0 chat"]').trigger('contextmenu')
    const keep = app.get('[role="menuitemcheckbox"]')
    expect(keep.attributes('aria-checked')).toBe('true')
    await keep.trigger('click')
    await flushPromises()
    expect(invokeCommand).toHaveBeenCalledWith('close_channel', {
      selection: selections.get('room0'),
    })
  } finally {
    app.unmount()
  }
})

test('mention highlighting follows the viewer independently of sound and gives way to deletion', async () => {
  const { app, open, feed, changeAccount } = openDesktop({
    channels: [{ ...pond, mentionSoundsMuted: true }],
  })
  try {
    await flushPromises()
    await open('pond')
    const post = feed('pond')
    post(message('login', 'Hi, @ME!'))
    const tagged = message('tagged', 'Twitch display name')
    if (tagged.kind === 'message') post({ ...tagged, mentionedUserIds: ['9'] })
    post(message('own', '@me', '9'))
    post(message('longer', 'somebody'))
    await flushPromises()
    const mentions = () =>
      app.findAll('.viewer-mention').map((row) => row.attributes('data-message-id'))
    expect(mentions()).toEqual(['login', 'tagged'])
    expect(app.get('[data-message-id="login"]').attributes('data-tooltip')).toBeUndefined()
    expect(invokeCommand).not.toHaveBeenCalledWith('play_mention_sound')
    post({ kind: 'delete', id: 'tagged', eventId: 'deleted' })
    await settleChat()
    expect(mentions()).toEqual(['login'])
    changeAccount({ kind: 'signed-in', viewer: { id: '27', login: 'other' }, generation: 1 })
    await flushPromises()
    expect(mentions()).toEqual([])
    expect(invokeCommand).not.toHaveBeenCalledWith('play_mention_sound')
  } finally {
    app.unmount()
  }
})
