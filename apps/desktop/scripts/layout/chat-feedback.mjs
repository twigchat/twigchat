import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import { room, settleChat, assertPixels } from './timeline.mjs'
import { themeColor } from './chat-appearance.mjs'

export async function verifyActionColorsAndToasts(page, width) {
  await room(page, 'pond').click()
  await page.evaluate(() => {
    for (const [id, action] of [
      ['action-color', true],
      ['ordinary-color', false],
    ]) {
      window.chatReplay.publish('pond', {
        kind: 'message',
        id,
        action,
        senderId: 'creek',
        senderName: 'Creek',
        senderColor: '#e6b36d',
        text: 'waves hello https://example.com @Pond',
        timestamp: '2026-12-08T15:00:00Z',
      })
    }
  })
  await settleChat(page)
  const action = page.locator('[data-message-id="action-color"]')
  const ordinary = page.locator('[data-message-id="ordinary-color"]')
  const color = (element) => element.evaluate((el) => getComputedStyle(el).color)
  for (const layout of ['Stacked', 'Inline']) {
    if (layout === 'Inline') {
      await page.getByRole('button', { name: 'Open Account' }).click()
      await page.getByRole('button', { name: 'Settings', exact: true }).click()
      const settings = page.getByRole('dialog', { name: 'Settings' })
      await settings.getByRole('radio', { name: 'Inline', exact: true }).check()
      await settings.getByRole('button', { name: 'Save', exact: true }).click()
      await room(page, 'pond').click()
    }
    assert.equal(await color(action.locator('p')), await color(action.locator('strong')))
    assert.equal(await color(action.locator('a')), await color(action.locator('strong')))
    assert.notEqual(await color(ordinary.locator('p')), await color(ordinary.locator('strong')))
  }

  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const composer = page.getByRole('region', { name: 'Message composer' })
  const before = await composer.boundingBox()
  await draft.fill('/help')
  await draft.press('Control+Enter')
  const toast = page.getByRole('complementary', { name: 'Chat notification' })
  await toast.waitFor()
  const chat = await page.getByRole('main').boundingBox()
  const bounds = await toast.boundingBox()
  assertPixels(bounds.x, chat.x)
  assertPixels(bounds.y, chat.y)
  assertPixels(bounds.width, chat.width)
  const corners = await toast.evaluate((el) => {
    const style = getComputedStyle(el)
    return [
      style.borderTopLeftRadius,
      style.borderTopRightRadius,
      style.borderBottomLeftRadius,
      style.borderBottomRightRadius,
    ]
  })
  assert.deepEqual(corners.slice(0, 2), ['0px', '0px'])
  assert.ok(corners.slice(2).every((corner) => parseFloat(corner) > 0))
  assert.equal(
    await toast.evaluate((el) => getComputedStyle(el).backgroundColor),
    await themeColor(page, '--color-accent'),
  )
  assertPixels((await composer.boundingBox()).y, before.y)
  assert.equal(await composer.locator('.compose-feedback').count(), 0)
  await toast.getByRole('button', { name: 'Dismiss notification' }).click()
  await toast.waitFor({ state: 'hidden' })
  await draft.press('Control+Enter')
  await toast.waitFor()
  await page.mouse.move(10, 10)
  await page.waitForTimeout(250)
  const directory = resolve('../../.scratch/chat-feedback/artifacts')
  await mkdir(directory, { recursive: true })
  await page.screenshot({ path: resolve(directory, `toast-${width}.png`) })
  await toast.getByRole('button', { name: 'Dismiss notification' }).click()
  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'action-color'))
  await page.locator('[data-message-id="action-color"].deleted').waitFor()
  assert.equal(
    await color(action.locator('p')),
    await themeColor(page, '--color-chat-message-deleted'),
  )
}
