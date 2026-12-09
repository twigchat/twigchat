import assert from 'node:assert/strict'
import { assertUnread, layout, room } from './timeline.mjs'

export async function verifyMentionSounds(page) {
  async function publish(login, id, text, fields = {}) {
    await page.evaluate(
      ([channel, message]) => window.chatReplay.publish(channel, message),
      [
        login,
        {
          kind: 'message',
          id,
          text,
          senderName: 'Creek',
          senderId: '8',
          timestamp: '2026-11-29T12:00:00Z',
          ...fields,
        },
      ],
    )
  }

  const sounds = () => page.evaluate(() => window.chatReplay.mentionSounds)

  async function toggle(login, label, wasOn) {
    await room(page, login).press('Shift+F10')
    const item = page.getByRole('menuitemcheckbox', { name: label, exact: true })
    assert.equal(await item.getAttribute('aria-checked'), String(wasOn))
    await item.press('Enter')
    await layout(page)
  }

  await room(page, 'pond').click()
  await publish('pond', 'tagged', 'hello @localized', { mentionedUserIds: ['1'] })
  await publish('pond', 'tagged', 'hello @localized', { mentionedUserIds: ['1'] })
  await publish('pond', 'self', '@viewer', { senderId: '1' })
  await publish('pond', 'partial', '@viewer_2 and @previewer')
  assert.equal(await sounds(), 1)

  // The viewer has another page in front while a background room receives the mention.
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('Emulation.setFocusEmulationEnabled', { enabled: false })
  const other = await page.context().newPage()
  try {
    await other.bringToFront()
    assert.ok(
      await page.evaluate(() => document.hidden || !document.hasFocus()),
      'Twigchat is in the background',
    )
    await publish('fern', 'background', 'hey, ViEwEr!')
    assert.equal(await sounds(), 2)
  } finally {
    await other.close()
    await page.bringToFront()
    await cdp.detach()
  }

  await toggle('fern', 'Mention sounds', true)
  await room(page, 'fern').click()
  await room(page, 'pond').click()
  await publish('fern', 'muted', '@viewer ping')
  await layout(page)
  await assertUnread(page, 'fern', true)
  assert.equal(await sounds(), 2)
  await toggle('pond', 'Local slow mode', false)
  await publish('pond', 'first', '@viewer ping')
  await publish('pond', 'repeat', '@viewer ping')
  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'first'))
  await toggle('pond', 'Local slow mode', true)
  assert.equal(await sounds(), 3)

  await page.evaluate(() => window.chatReplay.signOut())
  await layout(page)
  await publish('pond', 'guest', '@viewer')
  await page.evaluate(() => window.chatReplay.signIn({ id: '2', login: 'reed' }))
  await layout(page)
  await publish('pond', 'old-viewer', '@viewer')
  await publish('fern', 'still-muted', '@reed')
  assert.equal(await sounds(), 3)
  await toggle('fern', 'Mention sounds', false)
  assert.equal(await sounds(), 3)
  await publish('fern', 'new-viewer', '@reed')
  assert.equal(await sounds(), 4)
}
