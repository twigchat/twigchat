import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export async function verifyStreamPlayer(page) {
  const pond = room(page, 'pond')
  const fern = room(page, 'fern')
  const pane = page.getByRole('region', { name: 'Stream player' })
  const frame = pane.locator('iframe')
  const camera = 'https://camera.example/player'

  await page.route('https://player.twitch.tv/**', (route) =>
    route.fulfill({ contentType: 'text/html', body: 'Player' }),
  )

  async function waitForLinkPane(address = camera) {
    await page.waitForFunction((url) => {
      const native = window.chatReplay.linkPane
      const region = document.querySelector('.stream-pane')?.getBoundingClientRect()
      if (!region || native?.url !== url || !native.bounds) return false

      const scale = window.devicePixelRatio
      const { x, y, width, height } = native.bounds
      return (
        x === Math.round(region.left * scale) &&
        y === Math.round(region.top * scale) &&
        width === Math.round(region.right * scale) - x &&
        height === Math.round(region.bottom * scale) - y
      )
    }, address)
  }

  async function choose(channel, name) {
    await channel.press('Shift+F10')
    await page.getByRole('menuitem', { name, exact: true }).click()
  }

  assert.equal(await page.locator('iframe').count(), 0)
  await page.setViewportSize({ width: 500, height: 572 })
  await fern.click()
  await page.evaluate(() => {
    window.chatReplay.publish('fern', {
      kind: 'message',
      id: 'keep-chat-layout',
      senderId: '19',
      senderName: 'River',
      timestamp: new Date().toISOString(),
      text: 'Keeping this chat open',
    })
  })
  const row = page.locator('[data-message-id="keep-chat-layout"]')
  await row.waitFor()
  const chatSizing = () =>
    row.evaluate((message) => {
      const style = (selector) => getComputedStyle(document.querySelector(selector))
      return {
        username: style('[data-message-id="keep-chat-layout"] strong').fontSize,
        time: style('[data-message-id="keep-chat-layout"] time').fontSize,
        rowHeight: message.getBoundingClientRect().height,
        chatWidth: document.querySelector('main.chat').getBoundingClientRect().width,
        composerHeight: document.querySelector('.compose').getBoundingClientRect().height,
      }
    })
  const standalone = await chatSizing()
  assert.equal(standalone.username, '13px')
  await pond.press('Shift+F10')
  assert.equal(await page.getByRole('menuitem').first().textContent(), 'Open live')
  assert.equal(
    await page
      .getByRole('group', { name: 'Stream links' })
      .getByText('Twitch', { exact: true })
      .count(),
    0,
  )
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await page.setViewportSize({ width: 1460, height: 572 })
  await page.waitForFunction(() => !document.querySelector('.workspace.stacked'))
  await frame.waitFor()
  assert.deepEqual(await chatSizing(), standalone)
  const src = new URL(await frame.getAttribute('src'))
  assert.equal(src.hostname, 'player.twitch.tv')
  assert.equal(src.searchParams.get('channel'), 'pond')
  assert.equal(src.searchParams.get('autoplay'), 'true')
  assert.equal(src.searchParams.get('muted'), 'false')
  assert.equal(src.searchParams.get('parent'), new URL(page.url()).hostname)
  assert.equal(await fern.getAttribute('aria-current'), 'page')
  const video = await frame.boundingBox()
  assert.equal(video.width, 960)
  assert.equal(video.x, 60)
  assert.equal((await page.locator('nav.rail').boundingBox()).x, 0)
  assert.equal(video.height, 540)
  assert.deepEqual(video, await pane.boundingBox())
  assert.equal(
    await page
      .locator('.workspace > .region')
      .evaluate((el) => getComputedStyle(el).borderInlineStartWidth),
    '1px',
  )
  assert.equal(await pane.getByRole('button').count(), 0)
  const fernBox = await fern.boundingBox()
  await fern.click({ button: 'right', position: { x: 10, y: 8 } })
  const mouseMenu = await page.getByRole('menu').boundingBox()
  assert.equal(mouseMenu.x, fernBox.x + 10, 'the live channel menu opens at the right-click')
  assert.equal(mouseMenu.y, fernBox.y + 8)
  await page.keyboard.press('Escape')
  const channelUrl = 'https://www.twitch.tv/pond'
  await choose(pond, channelUrl)
  await waitForLinkPane(channelUrl)
  assert.equal(await frame.count(), 0)
  await fern.hover()
  await page.waitForFunction(() => window.chatReplay.sidebarTooltip?.label.startsWith('fern'))
  const tip = await page.evaluate(() => window.chatReplay.sidebarTooltip)
  const icon = await fern.boundingBox()
  assert.equal(tip.x, icon.x + icon.width + 6)
  assert.equal(tip.y, icon.y)
  assert.equal(await page.evaluate(() => window.chatReplay.linkPane.viewerId), '1')
  await page.evaluate(() => window.chatReplay.signOut())
  await page.waitForFunction(() => window.chatReplay.linkPane?.viewerId === null)
  await page.evaluate(() => window.chatReplay.signIn({ id: '2', login: 'brook' }))
  await page.waitForFunction(() => window.chatReplay.linkPane?.viewerId === '2')
  await page.evaluate(() => window.chatReplay.signIn())
  await page.waitForFunction(() => window.chatReplay.linkPane?.viewerId === '1')
  await choose(pond, 'Open live')
  await frame.waitFor()

  await page.setViewportSize({ width: 1400, height: 800 })
  assert.deepEqual(await frame.boundingBox(), await pane.boundingBox())
  await fern.dblclick()
  await pane.locator('iframe[aria-label="Twitch stream for fern"]').waitFor()

  await choose(pond, 'Manage stream links…')
  assert.equal(await page.getByRole('dialog').getByRole('textbox').count(), 1)
  await page.getByLabel('Player URL').fill(camera)
  await page.getByRole('button', { name: 'Save link' }).click()
  await page.getByRole('button', { name: `Remove ${camera}` }).waitFor()
  await page.getByRole('button', { name: 'Close Stream links for pond' }).click()
  await fern.press('Shift+F10')
  assert.equal(await page.getByRole('menuitem', { name: camera }).count(), 0)
  await page.keyboard.press('Escape')
  await choose(pond, camera)
  await waitForLinkPane()
  assert.equal(await frame.count(), 0)
  await pond.press('Shift+F10')
  await waitForLinkPane()
  const menu = await page.getByRole('menu').boundingBox()
  const channel = await pond.boundingBox()
  assert.equal(menu.x, channel.x + channel.width, 'the keyboard menu opens beside its channel')
  assert.equal(menu.y, channel.y)
  await page.keyboard.press('Escape')
  await waitForLinkPane()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.streamWindowChanges), [false, true])

  await page.setViewportSize({ width: 800, height: 820 })
  await waitForLinkPane()
  const stacked = await pane.boundingBox()
  assert.ok(Math.abs(stacked.width / stacked.height - 16 / 9) < 0.01)
  assert.ok((await page.locator('.region').boundingBox()).y >= stacked.y + stacked.height)
  await page.setViewportSize({ width: 360, height: 420 })
  await waitForLinkPane()
  await choose(pond, 'Open live')
  await page.waitForFunction(() => window.chatReplay.linkPane === null)
  await pane.getByText('Enlarge the window to watch here.').waitFor()
  assert.equal(await frame.count(), 0)
  await page.evaluate(() => window.chatReplay.signOut())
  const signIn = page.getByRole('button', { name: 'Sign in to send' })
  await signIn.waitFor()
  const guestComposer = page.getByRole('region', { name: 'Message composer' })
  const playerComposer = await guestComposer.boundingBox()
  await choose(pond, 'Close stream')
  await pane.waitFor({ state: 'detached' })
  assert.ok(await signIn.isVisible())
  assert.equal((await guestComposer.boundingBox()).height, playerComposer.height)
  await page.evaluate(() => window.chatReplay.signIn())
  assert.deepEqual(await page.evaluate(() => window.chatReplay.streamWindowChanges), [
    false,
    true,
    false,
  ])
  assert.equal(await fern.getAttribute('aria-current'), 'page')

  const home = page.getByRole('button', { name: 'Open Home' })
  await page.setViewportSize({ width: 1380, height: 572 })

  // The second selection starts playback while Home is already active.
  for (const action of ['Open live', camera]) {
    await choose(pond, action)
    if (action === camera) await waitForLinkPane()
    else await frame.waitFor()
    await home.click()
    await pane.waitFor({ state: 'detached' })
    await page.waitForFunction(() => window.chatReplay.linkPane === null)
    assert.equal(await home.getAttribute('aria-current'), 'page')
  }

  await fern.click()
  await choose(pond, 'Open live')
  await frame.waitFor()
  await choose(fern, 'Leave chat')
  await pane.waitFor({ state: 'detached' })
  assert.equal(await home.getAttribute('aria-current'), 'page')
  assert.equal(await page.evaluate(() => window.chatReplay.streamWindowChanges.at(-1)), false)
}
