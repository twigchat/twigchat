import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export function avatarFixture() {
  if (window.innerWidth === 360) {
    localStorage.setItem('chatAppearance', JSON.stringify({ layout: 'inline', showAvatars: true }))
  }

  const src =
    'data:image/svg+xml,' +
    encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>')
  const reads = []
  window.avatarReplay = {
    reads,
    read(ids) {
      reads.push(ids)
      return {
        avatars: Object.fromEntries(
          ids.map((id) => [id, id === '2' ? '/missing-profile.png' : src]),
        ),
      }
    },
    message(channel, id, senderId) {
      window.chatReplay.publish(channel, {
        kind: 'message',
        id,
        senderId,
        senderName: 'River',
        text: 'Evening!',
        timestamp: '2026-01-01T12:00:00Z',
      })
    },
  }
}

export async function verifyProfileAvatars(page) {
  const first = page.locator('[data-message-id="first"]')
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await page.evaluate(() => {
    window.avatarReplay.message('pond', 'first', '1')
    window.avatarReplay.message('pond', 'second', '2')
    window.avatarReplay.message('pond', 'repeat', '1')
  })
  await first.waitFor()
  if (page.viewportSize().width === 360) {
    assert.equal(await first.locator('.avatar').count(), 0)
  } else {
    assert.equal(await first.locator('.avatar.initial').innerText(), 'R')
  }
  assert.deepEqual(await page.evaluate(() => window.avatarReplay.reads), [])
  await page.evaluate(() => window.chatReplay.signIn())

  if (page.viewportSize().width === 360) {
    const settings = page.getByRole('dialog', { name: 'Settings' })
    await page.getByRole('button', { name: 'Open Account' }).click()
    await page.locator('.account-identity .profile-image').waitFor()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await settings.getByRole('radio', { name: 'Stacked' }).check()
    await settings.getByRole('checkbox', { name: 'Show chat avatars' }).uncheck()
    await settings.getByRole('button', { name: 'Save', exact: true }).click()
    await room(page, 'pond').click()
    assert.equal(await first.locator('.avatar').count(), 0)
    assert.deepEqual(await page.evaluate(() => window.avatarReplay.reads), [['1']])
    return
  }

  await first.locator('.profile-image').waitFor()
  await page.locator('[data-message-id="repeat"] .profile-image').waitFor()
  await page.waitForFunction(() =>
    document.querySelector('[data-message-id="second"] .avatar.initial')?.checkVisibility(),
  )
  await page.getByRole('button', { name: 'Open Account' }).click()
  await page.locator('.account-identity .profile-image').waitFor()
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'fern').click()
  await page.evaluate(() => window.avatarReplay.message('fern', 'first', '1'))
  await first.locator('.profile-image').waitFor()
  assert.deepEqual(await page.evaluate(() => window.avatarReplay.reads), [['1', '2']])
}
