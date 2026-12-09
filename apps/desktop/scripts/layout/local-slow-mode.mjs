import assert from 'node:assert/strict'
import { assertUnread, settleChat, room, timeline } from './timeline.mjs'

export async function verifyLocalSlowMode(page) {
  async function toggle(login, wasOn) {
    const entry = room(page, login)
    await entry.focus()
    await entry.press('Shift+F10')
    const item = page.getByRole('menuitemcheckbox', { name: 'Local slow mode' })
    assert.equal(await item.getAttribute('aria-checked'), String(wasOn))
    await item.press('Enter')
    await settleChat(page)
  }

  async function sendPair(login) {
    await page.evaluate((channel) => {
      for (const [id, text] of [
        ['original', 'hello chat'],
        ['repeat', 'hello  chat'],
      ]) {
        window.chatReplay.publish(channel, {
          kind: 'message',
          id,
          text,
          senderId: '8',
          senderName: 'Creek',
          timestamp: '2026-11-29T12:00:00Z',
        })
      }
    }, login)
    await settleChat(page)
  }

  const repeat = timeline(page).locator('[data-message-id="repeat"]')
  await room(page, 'pond').click()
  await sendPair('pond')
  await repeat.waitFor()
  await toggle('pond', false)
  assert.ok(await repeat.isHidden())
  assert.ok(await timeline(page).locator('[data-message-id="original"]').isVisible())

  await room(page, 'fern').click()
  await sendPair('fern')
  assert.ok(await repeat.isVisible())
  await page.evaluate(() => window.chatReplay.signOut())
  await settleChat(page)
  await page.evaluate(() => {
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'guest',
      text: 'hello chat \u034f',
      senderId: '8',
      senderName: 'Creek',
      timestamp: '2026-11-29T12:00:01Z',
    })
    window.chatReplay.deleteMessage('pond', 'repeat')
  })
  await settleChat(page)
  await assertUnread(page, 'pond', false)
  await room(page, 'pond').click()
  assert.equal(await timeline(page).locator('[data-message-id]').count(), 1)
  await toggle('pond', true)
  assert.equal(await repeat.getAttribute('aria-description'), 'Deleted message')
  assert.equal(await timeline(page).locator('[data-message-id]').count(), 3)
}
