import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export function badgeFixture() {
  if (window.innerWidth === 360) {
    localStorage.setItem('chatAppearance', JSON.stringify({ layout: 'inline', showAvatars: true }))
  }

  const reads = []
  const pond = Promise.withResolvers()
  const src =
    'data:image/svg+xml,' +
    encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18"/>')
  window.badgeReplay = {
    reads,
    finishPond: pond.resolve,
    async read(id) {
      reads.push(id ?? 'global')
      if (id === '51') await pond.promise
      if (id)
        return { 'subscriber/12': { title: id === '51' ? 'Pond regular' : 'Fern regular', src } }

      return {
        'moderator/1': { title: 'Moderator', src },
        'subscriber/12': { title: 'Global subscriber', src },
        'founder/0': { title: 'Founder', src: '/replay/missing-badge.png' },
      }
    },
    message(login) {
      window.chatReplay.publish(login, {
        kind: 'message',
        id: 'greeting',
        senderName: 'Creek',
        senderId: '8',
        text: 'Evening!',
        timestamp: '2026-01-01T12:00:00Z',
        badges: ['moderator/1', 'subscriber/12', 'founder/0'],
      })
    },
  }
}

export async function verifyChatBadges(page) {
  const row = page.locator('[data-message-id="greeting"]')
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await page.evaluate(() => window.badgeReplay.message('pond'))
  assert.deepEqual(await row.locator('.chat-badge').allTextContents(), [
    'Moderator',
    'Subscriber',
    'Founder',
  ])
  assert.deepEqual(await page.evaluate(() => window.badgeReplay.reads), [])

  await page.evaluate(() => window.chatReplay.signIn())
  // The room catalogue is still pending. A fresh message must not flash a global badge.
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'waiting',
      senderId: '8',
      senderName: 'Creek',
      text: 'Pending artwork',
      timestamp: new Date().toISOString(),
      badges: ['subscriber/12'],
    }),
  )
  assert.equal(await page.locator('[data-message-id="waiting"]').isVisible(), false)
  await room(page, 'fern').click()
  await page.evaluate(() => window.badgeReplay.message('fern'))
  await row.getByRole('img', { name: 'Fern regular' }).waitFor()
  await row.getByRole('img', { name: 'Fern regular' }).hover()
  assert.equal(await page.getByRole('tooltip').innerText(), 'Fern regular')
  await page.evaluate(() => window.badgeReplay.finishPond())
  await row.getByText('Founder', { exact: true }).waitFor()
  assert.equal(await row.getByRole('img', { name: 'Pond regular' }).count(), 0)

  await room(page, 'pond').click()
  await row.getByRole('img', { name: 'Pond regular' }).waitFor()
  await page.evaluate(() => window.chatReplay.signOut())
  await row.getByRole('img', { name: 'Pond regular' }).waitFor()
  assert.deepEqual((await page.evaluate(() => window.badgeReplay.reads)).sort(), [
    '51',
    '72',
    'global',
  ])
  const order = await row
    .locator('header')
    .evaluate((header) =>
      Array.from(header.children, (child) =>
        child.classList.contains('chat-badge') ? 'badge' : child.localName,
      ),
    )
  const badgesAndName = ['badge', 'badge', 'badge', 'strong']
  assert.deepEqual(
    order,
    page.viewportSize().width === 360 ? ['time', ...badgesAndName] : [...badgesAndName, 'time'],
  )
  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'greeting'))
  await page.locator('[data-message-id="greeting"].deleted').waitFor()
  assert.equal(
    await row
      .locator('.chat-badge')
      .first()
      .evaluate((el) => getComputedStyle(el).filter),
    'none',
  )
  for (const enabled of [true, false]) {
    await page.getByRole('button', { name: 'Open Account' }).click()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    const settings = page.getByRole('dialog', { name: 'Settings' })
    const toggle = settings.getByRole('checkbox', { name: 'Show only moderator badges' })
    assert.equal(await toggle.isChecked(), !enabled)
    await toggle.setChecked(enabled)
    const sample = settings.getByRole('list', { name: 'Message preview' })
    assert.equal(await sample.locator('.chat-badge').count(), enabled ? 1 : 2)
    await settings.getByRole('button', { name: 'Save', exact: true }).click()
    await room(page, 'pond').click()
    await row.getByRole('img', { name: 'Moderator' }).waitFor()
    await row
      .getByText('Founder', { exact: true })
      .waitFor({ state: enabled ? 'hidden' : 'visible' })
    assert.equal(await row.locator('.chat-badge').count(), enabled ? 1 : 3)
    assert.equal(
      await page.locator('[data-message-id="waiting"] .chat-badge').count(),
      enabled ? 0 : 1,
    )
  }
}
