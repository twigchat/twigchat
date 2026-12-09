import assert from 'node:assert/strict'
import { room } from './timeline.mjs'
import { themeColor } from './chat-appearance.mjs'
import archivedMessage from '../../tests/fixtures/archived-message.json' with { type: 'json' }

export async function verifyChatterProfile(page) {
  const calls = []
  const now = new Date().toISOString()
  const month = now.slice(0, 7)
  const photo = 'https://static-cdn.jtvnw.net/jtv_user_pictures/test-river-profile_image-70x70.png'
  const largePhoto = photo.replace('70x70', '300x300')
  let previewRequested = false
  let releaseHistory
  const historyReady = new Promise((resolve) => {
    releaseHistory = resolve
  })
  await page.route(/\/replay\/pond-house\.svg|\/emoticons\/v2\/25\//, (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28"/>',
    }),
  )
  for (const [url, size] of [[photo, 70], [largePhoto, 300]]) {
    await page.route(url, (route) => {
      if (size === 300) previewRequested = true
      return route.fulfill({
        contentType: 'image/svg+xml',
        body: `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}"/>`,
      })
    })
  }
  await page.evaluate((photo) => {
    window.avatarReplay = {
      read: (ids) => ({
        avatars: Object.fromEntries(ids.map((id) => [id, id === '19' ? photo : '/replay/pond-house.svg'])),
      }),
    }
  }, photo)
  await page.route('https://bestlogs.lurkology.com/**', async (route) => {
    const { pathname, searchParams } = new URL(route.request().url())
    calls.push(pathname)
    if (pathname === '/list') {
      assert.equal(searchParams.get('channel'), 'pond')
      assert.equal(searchParams.get('user'), 'river')
      return route.fulfill({
        json: {
          availableLogs: [month, '2021-03'].map((date) => ({
            year: date.slice(0, 4),
            month: date.slice(5),
          })),
        },
      })
    }
    const older = pathname.endsWith('/2021/03')
    await historyReady
    assert.equal(searchParams.get('json'), '1')
    const { decoded, raw } = archivedMessage
    return route.fulfill({
      json: {
        messages: older
          ? [
              { id: decoded.id, text: decoded.text, timestamp: decoded.timestamp, raw },
              ...Array.from({ length: 110 }, (_, i) => ({
                id: 'older-' + i,
                text: 'Earlier message ' + i,
                timestamp: new Date(Date.UTC(2021, 2, 1, 12, i)).toISOString(),
              })),
            ]
          : [
              { id: 'today', text: 'Today in the pond', timestamp: now },
              { id: 'greeting', text: 'Good evening', timestamp: now },
            ],
      },
    })
  })
  await room(page, 'pond').click()
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'greeting',
      senderId: '19',
      senderName: 'River',
      senderLogin: 'river',
      timestamp: new Date().toISOString(),
      text: 'Good evening',
    }),
  )
  const name = page.getByRole('button', { name: 'View profile for River' })
  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'greeting'))
  await name.waitFor()
  assert.deepEqual(calls, [])
  const avatar = page.getByRole('button', { name: 'Open profile for River' })
  await avatar.hover()
  const tooltipImage = page.getByRole('tooltip').locator('img')
  assert.equal(await tooltipImage.count(), 0)
  await avatar.focus()
  await avatar.press('Enter')
  const card = page.getByRole('dialog', { name: 'River' })
  await card.getByText('Twitch ID 19').waitFor()
  await card.getByText('About the river').waitFor()
  await card.getByText('Loading chat history…', { exact: true }).waitFor()
  assert.equal(previewRequested, false)
  const profilePhoto = card.getByRole('img', { name: 'Profile picture for River' })
  await profilePhoto.hover()
  await tooltipImage.waitFor()
  assert.equal(await tooltipImage.getAttribute('src'), largePhoto)
  await tooltipImage.evaluate((image) => image.decode())
  assert.ok((await tooltipImage.boundingBox()).width > (await profilePhoto.boundingBox()).width)
  await card.getByText('About the river').hover()
  await tooltipImage.waitFor({ state: 'hidden' })
  const archive = card.getByRole('region', { name: 'Archived chat messages' })
  const loadingCard = await card.boundingBox()
  const loadingArchive = await archive.boundingBox()
  releaseHistory()
  await card.locator('li.message.deleted').getByText('Good evening').waitFor()
  await card.getByText('Today in the pond', { exact: false }).waitFor()
  assert.deepEqual(await card.boundingBox(), loadingCard)
  assert.deepEqual(await archive.boundingBox(), loadingArchive)
  assert.equal(
    await card.locator('.dialog-body').evaluate((body) => body.scrollHeight - body.clientHeight),
    0,
    'profile details and the history area fit without scrolling the popup',
  )
  if (page.viewportSize().height > 420) {
    assert.equal(await archive.evaluate((list) => list.scrollHeight - list.clientHeight), 0)
  }
  const period = card.getByRole('combobox', { name: 'Chat history', exact: true })
  assert.equal(
    await period.evaluate((el) => getComputedStyle(el).borderTopColor),
    await themeColor(page, '--color-accent'),
  )
  assert.equal(
    await card
      .getByRole('button', { name: 'Block user', exact: true })
      .evaluate((el) => getComputedStyle(el).color),
    await themeColor(page, '--okayeg-orange'),
  )
  await period.selectOption('2021-03')
  await card.getByText('Earlier broadcast', { exact: false }).waitFor()
  assert.deepEqual(await card.boundingBox(), loadingCard)
  assert.equal((await archive.boundingBox()).height, loadingArchive.height)
  assert.equal(await card.locator('.dialog-body').evaluate((body) => body.scrollTop), 0)
  const archived = archive.locator('li.message').last()
  await archived.getByRole('img', { name: 'Kappa', exact: true }).waitFor()
  await archived.getByRole('img', { name: '4House', exact: true }).waitFor()
  assert.equal(await archived.getByRole('link').getAttribute('href'), 'https://example.org/')
  assert.equal(await archived.locator('.chat-badge').innerText(), 'VIP')
  assert.equal(
    await archived.locator('strong').evaluate((el) => getComputedStyle(el).color),
    'rgb(18, 52, 86)',
  )
  await archived.locator('.avatar img').waitFor()
  await page.waitForFunction(() => {
    const view = document.querySelector('.archive-scroll')
    return (
      view.scrollTop > 0 && Math.abs(view.scrollHeight - view.clientHeight - view.scrollTop) <= 1
    )
  })
  assert.equal(await archive.locator('li').count(), 100)
  assert.match(await archive.locator('li').first().innerText(), /Earlier message 11/)
  const before = await card.boundingBox()
  await archive.getByRole('button', { name: 'Show older messages' }).click()
  assert.equal(await archive.locator('li').count(), 111)
  await archive.locator('li').first().getByText('Earlier message 0', { exact: true }).waitFor()
  assert.equal((await card.boundingBox()).height, before.height)
  await card.getByRole('combobox').selectOption('today')
  await card.getByText('Today in the pond', { exact: false }).waitFor()
  assert.equal(calls.length, 3)
  await card.getByRole('button', { name: 'Close River' }).click()
  await name.click()
  await card.getByText('Twitch ID 19').waitFor()
  await card.getByRole('button', { name: 'Block user', exact: true }).click()
  await card.getByRole('button', { name: 'In blocked users' }).waitFor()
  await card.getByRole('button', { name: 'Close River' }).click()
  await name.waitFor({ state: 'detached' })
}
