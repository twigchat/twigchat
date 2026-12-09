import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export async function verifyGoLiveNotifications(page) {
  await page.clock.install()
  await page.reload()
  const pond = room(page, 'pond')
  const fern = room(page, 'fern')
  const setting = page.getByRole('menuitemcheckbox', { name: 'Go-live notifications' })
  const categorySetting = page.getByRole('menuitemcheckbox', {
    name: 'Category change notifications',
  })
  const alerts = () => page.evaluate(() => window.chatReplay.liveNotifications)

  await pond.getByText('LIVE', { exact: true }).waitFor()
  await page.evaluate(() => {
    for (const room of ['pond', 'fern'])
      window.chatReplay.publish(room, { kind: 'stream-watch', active: true })
  })
  assert.deepEqual(await alerts(), [])
  await fern.press('Shift+F10')
  assert.equal(await setting.getAttribute('aria-checked'), 'true')
  assert.equal(await categorySetting.getAttribute('aria-checked'), 'false')
  await setting.press('Enter')
  await fern.press('Shift+F10')
  assert.equal(await setting.getAttribute('aria-checked'), 'false')
  assert.equal(await categorySetting.getAttribute('aria-checked'), 'false')
  await setting.press('Escape')

  await page.evaluate(() => {
    window.chatReplay.streams = [
      { id: '51', streamId: 'pond-evening', title: 'Evening fishing' },
      { id: '72', streamId: 'fern-one', title: 'Forest walk' },
    ]
    window.chatReplay.publish('fern', { kind: 'stream-online', streamId: 'fern-one' })
    window.chatReplay.publish('pond', { kind: 'stream-online', streamId: 'pond-evening' })
  })
  await fern.getByText('LIVE', { exact: true }).waitFor()
  await page.waitForFunction(() => window.chatReplay.liveNotifications.length === 1)
  const pondAlert = {
    channelLogin: 'pond',
    channelName: 'pond on the river',
    streamTitle: 'Evening fishing',
  }
  assert.deepEqual(await alerts(), [pondAlert])

  await fern.press('Shift+F10')
  await setting.press('Enter')
  await page.clock.fastForward(61_000)
  assert.deepEqual(await alerts(), [pondAlert])
  await page.evaluate(() => {
    window.chatReplay.streams = [
      ...window.chatReplay.streams.filter(({ id }) => id !== '72'),
      { id: '72', streamId: 'fern-two', title: 'Forest art' },
    ]
    window.chatReplay.publish('fern', { kind: 'stream-online', streamId: 'fern-two' })
  })
  await page.waitForFunction(() => window.chatReplay.liveNotifications.length === 2)
  assert.deepEqual(await alerts(), [
    pondAlert,
    { channelLogin: 'fern', channelName: 'fern on the river', streamTitle: 'Forest art' },
  ])
}

async function assertIndicatorsFit(button) {
  const { withinColumn, withinButton, overlap, clipped } = await button.evaluate((element) => {
    const bounds = element.getBoundingClientRect()
    const column = element.closest('nav, ul').getBoundingClientRect()
    const badges = [...element.querySelectorAll('.stream-status, .count, .unread')]
    const boxes = badges.map((badge) => badge.getBoundingClientRect())

    return {
      withinColumn: bounds.left >= column.left - 1 && bounds.right <= column.right + 1,
      withinButton: boxes.every(
        (box) =>
          box.width > 0 &&
          box.height > 0 &&
          box.left >= bounds.left - 1 &&
          box.right <= bounds.right + 1 &&
          box.top >= bounds.top - 1 &&
          box.bottom <= bounds.bottom + 1,
      ),
      overlap: boxes.some((box, i) =>
        boxes
          .slice(i + 1)
          .some(
            (other) =>
              box.left < other.right &&
              box.right > other.left &&
              box.top < other.bottom &&
              box.bottom > other.top,
          ),
      ),
      clipped: badges.some((badge) => badge.scrollWidth > badge.clientWidth + 1),
    }
  })

  assert.ok(withinColumn, 'channel button fits the sidebar or search result list')
  assert.ok(withinButton, 'stream indicators fit within the channel button')
  assert.equal(overlap, false, 'stream indicators and unread dot remain separate')
  assert.equal(clipped, false, 'viewer counts and stream badges remain legible')
}

async function assertUnknown(button) {
  assert.equal(await button.locator('.stream-status, .count').count(), 0)
  const tooltip = await button.getAttribute('data-tooltip')
  const description = await button.getAttribute('aria-description')

  assert.doesNotMatch([tooltip, description].join(' '), /\b(live|offline|viewers?)\b/i)
}

export async function verifyStreamDetails(page) {
  const rail = (login) => page.getByRole('button', { name: `Open ${login} chat`, exact: true })
  const results = page.getByRole('list', { name: 'Matching Twitch channels' })
  const result = (login) => results.getByRole('button').filter({ hasText: `${login} on the river` })
  const pond = rail('pond')
  const fern = rail('fern')

  const thumbnail = 'https://static-cdn.jtvnw.net/previews-ttv/live_user_pond-320x180.jpg'
  let previewReads = 0
  await page.route(thumbnail, (route) => {
    previewReads++
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"/>',
    })
  })
  await pond.getByText('LIVE', { exact: true }).waitFor()
  assert.equal(previewReads, 0)
  await pond.hover()
  const tip = page.getByRole('tooltip')
  await tip.locator('img').waitFor()
  assert.deepEqual(await tip.locator('span').allTextContents(), [
    'pond on the river',
    'Fishing by the old bridge at sunset',
    'Stardew Valley',
    'Live for 1h 15m',
  ])
  await page.keyboard.press('Escape')
  await tip.waitFor({ state: 'hidden' })
  await assertUnknown(fern)
  await page.evaluate(() => window.chatReplay.messages('pond', 0, 1))
  await pond.locator('.unread').waitFor()
  const openSearch = () => page.getByRole('button', { name: 'Search chats' }).click()
  await openSearch()
  await page.getByRole('textbox', { name: 'Search Twitch channels' }).fill('river')
  await result('fern').getByText('Offline', { exact: true }).waitFor()
  await result('reed').locator('.count').waitFor()

  for (const button of [pond, result('pond')]) {
    assert.equal(await button.locator('.stream-status').innerText(), 'LIVE')
    assert.match(
      await button.locator('.count').innerText(),
      button === pond ? /^0$/ : /^0\s+viewers$/i,
    )
    const tooltip = await button.getAttribute('data-tooltip')
    for (const detail of ['Fishing by the old bridge at sunset', 'Stardew Valley']) {
      assert.ok(tooltip?.includes(detail), `channel tooltip includes "${detail}"`)
    }
    await assertIndicatorsFit(button)
  }
  assert.equal(await fern.locator('.stream-status').count(), 0)
  assert.match(await fern.getAttribute('aria-description'), /Offline/)
  for (const button of [fern, result('fern')]) {
    assert.equal(await button.locator('.count').count(), 0)
    assert.equal(await button.locator('.avatar').innerText(), 'F')
    assert.ok((await button.getAttribute('data-tooltip'))?.includes('Forest walk'))
    await assertIndicatorsFit(button)
  }
  await assertUnknown(result('drift'))
  assert.equal(await result('drift').locator('.avatar').innerText(), 'D')
  assert.match(await result('reed').locator('.count').innerText(), /^12,345\s+viewers$/i)
  await assertIndicatorsFit(result('reed'))
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))

  await result('reed').click()
  const reed = rail('reed')
  await reed.press('Shift+F10')
  await page.getByRole('menuitemcheckbox', { name: 'Keep connection' }).click()
  await page.getByRole('button', { name: 'Open Home' }).click()
  await page.evaluate(() => window.chatReplay.messages('reed', 0, 1))
  await reed.locator('.unread').waitFor()
  assert.match(await reed.locator('.count').innerText(), /^12\.3k$/)
  assert.ok((await reed.getAttribute('aria-description'))?.includes('12,345 viewers'))
  await assertIndicatorsFit(reed)

  await page.evaluate(() => window.chatReplay.signOut())
  await openSearch()
  const search = page.getByRole('textbox', { name: 'Twitch channel login' })
  await search.fill('fern')
  const saved = page.getByRole('list', { name: 'Saved channels' }).getByRole('button')
  for (const button of [pond, fern, saved]) {
    await assertUnknown(button)
    assert.ok(await button.locator('.avatar').isVisible())
  }
  assert.equal(await saved.locator('.avatar').innerText(), 'F')
}
