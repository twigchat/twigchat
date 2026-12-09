import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export async function verifyWhispers(page) {
  await page.route('https://bestlogs.lurkology.com/**', (route) =>
    route.fulfill({ json: { availableLogs: [] } }),
  )
  await page.evaluate(() =>
    window.chatReplay.signIn({ id: '1', login: 'viewer', canWhisper: true }),
  )
  const channel = room(page, 'pond')
  await channel.click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('/')
  await page.getByRole('option', { name: '/w username (open a private whisper)' }).click()
  await draft.fill('/w fern private draft')
  await draft.press('Control+Enter')
  const privateDraft = page.getByRole('textbox', { name: 'Private message to @fern' })
  await privateDraft.waitFor()
  assert.equal(await privateDraft.inputValue(), 'private draft')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.whisperSends), [])
  await privateDraft.press('Enter')
  await page
    .getByRole('list', { name: 'Chat messages' })
    .getByText('private draft', { exact: true })
    .waitFor()
  const sent = await page.evaluate(() => window.chatReplay.whisperSends)
  assert.equal(sent.length, 1)
  assert.equal(sent[0].viewerId, '1')
  assert.equal(sent[0].recipientId, '72')
  assert.equal(sent[0].text, 'private draft')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [])
  await privateDraft.fill('unfinished reply')
  await channel.click()
  assert.equal(await draft.textContent(), '')
  await page.evaluate(() => {
    window.oldInbox = window.chatReplay.inbox
    window.privateLine = {
      id: 'received',
      senderId: '72',
      senderLogin: 'fern',
      senderName: 'Fern',
      text: 'private reply',
      timestamp: new Date().toISOString(),
    }
    window.oldInbox.onmessage(window.privateLine)
    window.oldInbox.onmessage(window.privateLine)
  })
  const entry = page.getByRole('button', { name: 'Open whisper from @fern' })
  await entry.locator('.unread').waitFor()
  await entry.dragTo(room(page, 'fern'), { targetPosition: { x: 15, y: 2 } })
  const chats = page.locator('nav .channels button')
  assert.equal(await chats.first().getAttribute('aria-label'), 'Open pond chat')
  assert.equal(await chats.nth(1).getAttribute('aria-label'), 'Open whisper from @fern')
  await entry.click()
  assert.equal(await privateDraft.inputValue(), 'unfinished reply')
  const lines = page.getByRole('list', { name: 'Chat messages' })
  assert.equal(await lines.getByText('private reply', { exact: true }).count(), 1)
  assert.equal(await entry.locator('.unread').count(), 0)
  await page.evaluate(() => {
    window.pendingWhisper = new Promise((resolve) => {
      window.finishWhisper = resolve
    })
  })
  await privateDraft.press('Control+Enter')
  await page.waitForFunction(() => window.chatReplay.whisperSends.length === 2)
  await page.evaluate(() => {
    window.chatReplay.signIn({ id: '9', login: 'another', canWhisper: true })
    window.oldInbox.onmessage({ ...window.privateLine, id: 'late' })
    window.finishWhisper()
  })
  await entry.waitFor({ state: 'detached' })
  assert.equal(await privateDraft.count(), 0)
  assert.equal(await page.getByText('private reply', { exact: true }).count(), 0)
  await channel.click()
  await draft.fill('unfinished public draft')
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      ...window.privateLine,
      id: 'public-greeting',
      text: 'Hello from the pond',
    }),
  )
  await page.getByRole('button', { name: 'View profile for Fern' }).click()
  const profile = page.getByRole('dialog', { name: 'Fern' })
  const whisperButton = profile.getByRole('button', { name: 'Whisper', exact: true })
  const blockButton = profile.getByRole('button', { name: 'Block user', exact: true })
  const whisperBounds = await whisperButton.boundingBox()
  const blockBounds = await blockButton.boundingBox()
  assert.equal(whisperBounds.y, blockBounds.y)
  assert.ok(whisperBounds.x + whisperBounds.width <= blockBounds.x)
  await whisperButton.click()
  await privateDraft.waitFor()
  await profile.waitFor({ state: 'detached' })
  assert.equal(await privateDraft.inputValue(), '')
  assert.ok(await privateDraft.evaluate((field) => document.activeElement === field))
  assert.equal(await lines.locator('li').count(), 0)
  assert.equal(await page.evaluate(() => window.chatReplay.whisperSends.length), 2)
  await channel.click()
  assert.equal(await draft.textContent(), 'unfinished public draft')
  await entry.click()
  await page.evaluate(() => window.chatReplay.signOut())
  await entry.waitFor({ state: 'detached' })
  assert.equal(await privateDraft.count(), 0)
}

export async function verifyLeaveWhisper(page) {
  await page.evaluate(() => {
    window.chatReplay.signIn({ id: '1', login: 'viewer', canWhisper: true })
  })
  await page.waitForFunction(() => !!window.chatReplay.inbox)
  const receive = (id, text) =>
    page.evaluate(
      ({ id, text }) => {
        window.chatReplay.inbox.onmessage({
          id,
          text,
          senderId: '72',
          senderLogin: 'fern',
          senderName: 'Fern',
          timestamp: new Date().toISOString(),
        })
      },
      { id, text },
    )

  const channel = room(page, 'pond')
  const entry = page.getByRole('button', { name: 'Open whisper from @fern' })
  const menu = page.getByRole('menu', { name: '@fern whisper actions' })
  const leave = menu.getByRole('menuitem', { name: 'Leave chat' })
  const draft = page.getByRole('textbox', { name: 'Private message to @fern' })
  await receive('first', 'First whisper')
  await entry.click()
  await draft.fill('Unfinished whisper')
  await channel.click()
  await entry.click({ button: 'right' })
  assert.deepEqual(await menu.getByRole('menuitem').allTextContents(), ['Leave chat'])
  assert.equal(await menu.getByRole('menuitemcheckbox').count(), 0)
  await leave.click()
  await entry.waitFor({ state: 'detached' })
  assert.equal(await channel.getAttribute('aria-current'), 'page')

  await receive('second', 'Another whisper')
  await entry.click()
  await page.getByText('Another whisper', { exact: true }).waitFor()
  assert.equal(await draft.inputValue(), '')
  assert.equal(await page.getByText('First whisper', { exact: true }).count(), 0)
  await entry.press('Shift+F10')
  await menu.press('Escape')
  await menu.waitFor({ state: 'detached' })
  assert.ok(await entry.evaluate((button) => document.activeElement === button))
  await entry.press('Shift+F10')
  await menu.press('ArrowDown')
  await page.keyboard.press('Enter')
  await entry.waitFor({ state: 'detached' })
  assert.equal(
    await page.getByRole('button', { name: 'Open Home' }).getAttribute('aria-current'),
    'page',
  )
  assert.ok(
    await page
      .getByRole('button', { name: 'Search chats' })
      .evaluate((button) => document.activeElement === button),
  )
}
