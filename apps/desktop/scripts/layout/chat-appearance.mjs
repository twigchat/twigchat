import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { assertPixels, assertPlace, layout, messages, placeRow, room } from './timeline.mjs'

export async function verifyChatAppearance(page) {
  const settings = page.getByRole('dialog', { name: 'Settings' })
  const stacked = settings.getByRole('radio', { name: 'Stacked' })
  const inline = settings.getByRole('radio', { name: 'Inline' })
  const avatars = settings.getByRole('checkbox', { name: 'Show chat avatars' })
  const font = settings.getByRole('spinbutton', { name: /Chat font size/ })
  const emoteSize = settings.getByRole('spinbutton', { name: /Emote size/ })
  const size = (locator) => locator.evaluate((el) => parseFloat(getComputedStyle(el).fontSize))
  const row = page.locator('[data-message-id="pond-44"]')

  async function openSettings() {
    await page.getByRole('button', { name: 'Open Account' }).click()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
  }

  async function save() {
    await settings.getByRole('button', { name: 'Save', exact: true }).click()
    await settings.waitFor({ state: 'hidden' })
  }

  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await messages(page, 'pond', 1, 110)
  await page.evaluate(() => {
    for (const [id, highlight, senderColor] of [
      ['first', 'first-message', '#8AC4DE'],
      ['redeemed', 'channel-points', undefined],
    ]) {
      window.chatReplay.publish('pond', {
        kind: 'message',
        id,
        senderId: 'creek',
        senderName: 'Creek',
        text: 'Evening!',
        timestamp: '2026-01-01T12:02:00Z',
        highlight,
        senderColor,
      })
    }
  })
  await verifyMessageColors(page)
  assert.equal(await row.locator('.avatar.initial').innerText(), 'R')
  assert.equal(await size(row.locator('p')), 16)
  const draftSize = await size(page.getByRole('textbox', { name: 'Message draft' }))
  const timeSize = await size(row.locator('time'))
  const header = await row.locator('header').boundingBox()
  assert.ok((await row.locator('p').boundingBox()).y >= header.y + header.height - 1)

  await openSettings()
  assert.ok(await stacked.isChecked())
  assert.ok(await avatars.isChecked())
  await avatars.uncheck()
  await save()
  await room(page, 'pond').click()
  assert.equal(await row.locator('.avatar').count(), 0)
  await placeRow(page, 'pond-44', -32)

  await openSettings()
  await inline.check()
  assert.ok(await avatars.isHidden())
  const preview = settings.getByRole('list', { name: 'Message preview' })
  assert.ok(await preview.getByRole('img', { name: 'okayeg' }).isVisible())
  assert.equal(await preview.locator('.avatar').count(), 0)
  assert.equal(await preview.locator('button').count(), 0)
  await save()
  await room(page, 'pond').click()
  await layout(page)
  await assertPlace(page, 'pond-44', 0)
  await verifyMessageColors(page)
  assert.equal(await row.locator('.avatar').count(), 0)
  const time = await row.locator('time').boundingBox()
  const name = await row.locator('strong').boundingBox()
  const body = await row.locator('p').boundingBox()
  assert.ok(time.x + time.width <= name.x && name.x + name.width <= body.x)
  assert.ok(body.y < time.y + time.height && time.y < body.y + body.height)
  assert.equal(await row.locator('strong').innerText(), 'River:')

  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'first'))

  await page.locator('[data-message-id="first"].deleted').waitFor()
  const deleted = page.locator('[data-message-id="first"]')
  assert.equal(await deleted.getAttribute('aria-description'), 'Deleted message')
  assert.equal(await deleted.locator('p').textContent(), 'Evening!')
  assert.deepEqual(
    await deleted.evaluate((element) => [
      getComputedStyle(element).backgroundColor,
      getComputedStyle(element.querySelector('strong')).color,
    ]),
    [
      await themeColor(page, '--color-deleted-surface'),
      await themeColor(page, '--color-chat-message-deleted'),
    ],
  )

  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'pond-44'))

  await page.locator('[data-message-id="pond-44"].deleted').waitFor()
  // The retained top row can be covered by the signed-out toast in compact chat.
  const dismiss = page.getByRole('button', { name: 'Dismiss notification' })
  if (await dismiss.isVisible()) await dismiss.click()
  await row.hover()
  await row.locator('[data-tooltip="Copy to draft"]').click()
  assert.equal(await row.getAttribute('aria-description'), 'Deleted message')
  assert.equal(
    await page.getByRole('textbox', { name: 'Message draft' }).textContent(),
    await row.locator('p').textContent(),
  )

  await page.evaluate(() => window.chatReplay.signIn())
  await room(page, 'fern').click()
  await messages(page, 'fern', 1)
  assert.ok(await page.locator('[data-message-id="fern-1"].inline').isVisible())
  await page.reload()
  await openSettings()
  assert.ok(await inline.isChecked())
  await stacked.check()
  assert.equal(await avatars.isChecked(), false)
  await avatars.check()
  await settings.getByRole('button', { name: 'Close Settings' }).click()
  await openSettings()
  assert.ok(await inline.isChecked())
  await stacked.check()
  assert.equal(await avatars.isChecked(), false)
  await avatars.check()
  for (const percent of [50, 100, 120, 300, 150]) {
    await font.fill(String(percent))
    assert.equal(await size(settings.locator('.sample p')), (16 * percent) / 100)
    assertPixels((await preview.locator('p img').boundingBox()).height, 33.6)
    await emoteSize.fill(String(percent))
    assertPixels((await preview.locator('p img').boundingBox()).height, (33.6 * percent) / 100)
    assert.equal(await size(settings.locator('.sample p')), (16 * percent) / 100)
    await emoteSize.fill('100')
  }
  await emoteSize.fill('150')
  await save()
  await room(page, 'fern').click()
  await messages(page, 'fern', 2)
  await page.locator('[data-message-id="fern-2"]').waitFor()
  const finalRow = page.locator('[data-message-id="fern-2"]')
  assert.equal(await size(finalRow.locator('p')), 24)
  assert.equal(await size(finalRow.locator('time')), timeSize * 1.5)
  assert.equal(await size(page.getByRole('textbox', { name: 'Message draft' })), draftSize)
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await page.route('**/replay/fern-wave.gif', (route) =>
    route.fulfill({
      path: fileURLToPath(new URL('../../tests/fixtures/animated-reaction.gif', import.meta.url)),
      contentType: 'image/gif',
    }),
  )
  await draft.fill('Wave')
  await draft.press('Space')
  await page.evaluate(() =>
    window.chatReplay.publish('fern', {
      kind: 'message',
      id: 'scaled',
      senderName: 'Creek',
      senderId: '8',
      text: 'Wave',
      fragments: [{ kind: 'text', text: 'Wave' }],
      timestamp: new Date().toISOString(),
    }),
  )
  for (const container of [draft, page.locator('[data-message-id="scaled"]')]) {
    const emote = container.getByRole('img', { name: 'Wave', exact: true })
    const { width, height } = await emote.boundingBox()
    assertPixels(width, 126)
    assertPixels(height, 50.4)
  }
  assert.equal(await finalRow.locator('.avatar.initial').innerText(), 'R')
  await page.reload()
  await openSettings()
  assert.equal(await font.inputValue(), '150')
  assert.equal(await emoteSize.inputValue(), '150')
}

export async function themeColor(page, token) {
  return page.evaluate((name) => {
    const swatch = document.createElement('span')
    swatch.style.color = `var(${name})`
    document.body.append(swatch)
    const color = getComputedStyle(swatch).color
    swatch.remove()

    return color
  }, token)
}

async function verifyMessageColors(page) {
  for (const [id, description, background, senderColor] of [
    ['first', 'First message in this channel', '--color-first-message', 'rgb(138, 196, 222)'],
    [
      'redeemed',
      'Highlighted with Channel Points',
      '--color-highlighted-message',
      await themeColor(page, '--color-chat-name-default'),
    ],
  ]) {
    const row = page.locator(`[data-message-id="${id}"]`)
    assert.equal(await row.getAttribute('aria-description'), description)
    assert.equal(
      await row.evaluate((el) => getComputedStyle(el).backgroundColor),
      await themeColor(page, background),
    )
    assert.equal(
      await row.locator('strong').evaluate((el) => getComputedStyle(el).color),
      senderColor,
    )
  }
}
