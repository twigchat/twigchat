import assert from 'node:assert/strict'
import { assertUnread, settleChat, room, timeline } from './timeline.mjs'

export async function verifyChatFilters(page) {
  async function open(section) {
    await page.getByRole('button', { name: 'Open Account', exact: true }).click()
    await page.getByRole('button', { name: section, exact: true }).click()

    return page.getByRole('dialog', { name: section })
  }

  async function add(dialog, value) {
    await dialog.getByRole('textbox').fill(value)
    await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  }

  async function rows() {
    await settleChat(page)

    return timeline(page)
      .locator('[data-message-id]')
      .evaluateAll((elements) => elements.map((el) => el.dataset.messageId))
  }

  let dialog = await open('User filters')
  await add(dialog, '@SpAmBoT')
  await dialog.getByRole('button', { name: 'Remove spambot' }).waitFor()
  await dialog.getByRole('textbox').fill('SPAMBOT')
  assert.ok(await dialog.getByRole('button', { name: 'Add', exact: true }).isDisabled())
  await dialog.getByRole('button', { name: 'Close User filters' }).click()
  dialog = await open('Message filters')
  await add(dialog, 'spoiler')
  await dialog.getByRole('checkbox', { name: 'Built-in weeb filter' }).check()
  await page.reload()
  await room(page, 'pond').click()

  await page.evaluate(() => {
    for (const login of ['pond', 'fern']) {
      for (const [id, senderLogin, text] of [
        ['term', 'creek', 'SPOILERS ahead'],
        ['built-in', 'creek', 'ayaya'],
        ['bot', 'spambot', 'news'],
      ]) {
        window.chatReplay.publish(login, {
          kind: 'message',
          id,
          senderId: senderLogin,
          senderLogin,
          senderName: 'Chatter',
          text,
          timestamp: '2026-01-01T12:00:00Z',
        })
      }
    }
  })
  assert.deepEqual(await rows(), [])
  await assertUnread(page, 'fern', false)
  await page.evaluate(() => {
    window.chatReplay.deleteMessage('fern', 'bot')
    window.chatReplay.publish('fern', {
      kind: 'message',
      id: 'direct',
      text: 'spoiler for @Viewer!',
      senderName: 'Spambot',
      senderId: 'spambot',
      senderLogin: 'spambot',
      timestamp: '2026-01-01T12:00:01Z',
    })
  })
  await settleChat(page)
  await assertUnread(page, 'fern', true)
  await room(page, 'fern').click()
  assert.deepEqual(await rows(), ['direct'])
  await page.evaluate(() => window.chatReplay.signOut())
  assert.deepEqual(await rows(), [])
  dialog = await open('User filters')
  await dialog.getByRole('button', { name: 'Remove spambot' }).click()
  await dialog.getByRole('button', { name: 'Close User filters' }).click()
  await room(page, 'fern').click()
  assert.deepEqual(await rows(), ['bot'])
  assert.equal(
    await timeline(page).locator('[data-message-id="bot"]').getAttribute('aria-description'),
    'Deleted message',
  )

  dialog = await open('Message filters')
  await dialog.getByRole('button', { name: 'Remove spoiler' }).click()
  await dialog.getByRole('checkbox', { name: 'Built-in weeb filter' }).uncheck()
  await dialog.getByRole('button', { name: 'Close Message filters' }).click()
  await room(page, 'fern').click()
  assert.deepEqual(await rows(), ['term', 'built-in', 'bot', 'direct'])
  await room(page, 'pond').click()
  assert.deepEqual(await rows(), ['term', 'built-in', 'bot'])
}
