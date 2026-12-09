import assert from 'node:assert/strict'
import { room } from './timeline.mjs'
import { copyDraft } from './draft-clipboard.mjs'

export async function verifyChatMentions(page) {
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const list = page.getByRole('listbox', { name: 'Recent chatters' })
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await page.evaluate(() => {
    for (const [login, id, senderId, senderLogin] of [
      ['pond', 'a', '1', 'river_fern'],
      ['pond', 'b', '2', 'riverstone'],
      ['pond', 'c', '1', 'river_fern'],
      ['fern', 'd', '3', 'other_room'],
    ]) {
      window.chatReplay.publish(login, {
        kind: 'message',
        id,
        senderId,
        senderLogin,
        senderName: '川',
        text: 'Hello!',
        timestamp: '2026-01-01T12:00:00Z',
      })
    }
  })
  await draft.pressSequentially('Hi (@RI')
  await list.waitFor()
  assert.deepEqual(await list.getByRole('option').allTextContents(), ['@river_fern', '@riverstone'])
  await draft.press('ArrowDown')
  assert.equal(
    await draft.getAttribute('aria-activedescendant'),
    await list.getByRole('option', { selected: true }).getAttribute('id'),
  )
  await draft.press('Enter')
  await list.waitFor({ state: 'hidden' })
  assert.equal(await copyDraft(draft), 'Hi (@riverstone ')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [])
  await draft.press('End')
  await draft.press('Control+z')
  assert.equal(await copyDraft(draft), 'Hi (@RI')

  await draft.fill('Hello @rstone, everyone')
  await draft.press('Home')
  for (let i = 0; i < 'Hello @r'.length; i++) await draft.press('ArrowRight')
  await draft.pressSequentially('i')
  await list.getByRole('option', { name: '@river_fern', exact: true }).click()
  assert.equal(await copyDraft(draft), 'Hello @river_fern, everyone')
  assert.ok(await draft.evaluate((field) => document.activeElement === field))

  await room(page, 'fern').click()
  await draft.pressSequentially('@')
  assert.deepEqual(await list.getByRole('option').allTextContents(), ['@other_room'])
  await draft.press('Escape')
  await list.waitFor({ state: 'hidden' })
  assert.equal(await draft.innerText(), '@')
  await draft.pressSequentially('oth')
  await draft.press('Tab')
  await page.evaluate(() => window.chatReplay.signIn())
  await draft.pressSequentially('hello')
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), '@other_room hello')
}

export async function verifyKickMentions(page) {
  const photo = 'https://files.kick.com/images/user/607/profile_image/conversion/pond-medium.webp'
  const largePhoto = photo.replace('-medium.webp', '-fullsize.webp')

  for (const [url, size] of [[photo, 96], [largePhoto, 320]]) {
    await page.route(url, (route) =>
      route.fulfill({
        contentType: 'image/svg+xml',
        body: `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}"/>`,
      }),
    )
  }
  await page.getByRole('button', { name: 'Open sunset Kick chat' }).click()
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.includes('sunset'))
  await page.evaluate(
    (photo) =>
      window.chatReplay.publish('sunset', {
        kind: 'message',
        id: 'kick-mention',
        text: 'Hello @Pond-Racer!',
        senderName: 'Pond-Racer',
        senderLogin: 'pond-racer',
        senderId: '607',
        senderAvatarUrl: photo,
        timestamp: '2026-01-01T12:00:00Z',
      }),
    photo,
  )
  await page.getByRole('button', { name: '@Pond-Racer', exact: true }).click()
  const profile = page.getByRole('dialog')
  await profile.getByText('Kick ID 607', { exact: true }).waitFor()
  const profilePhoto = profile.getByRole('img', { name: 'Profile picture for Pond-Racer' })
  await profilePhoto.hover()
  const preview = page.getByRole('tooltip').locator('img')
  await preview.waitFor()
  assert.equal(await preview.getAttribute('src'), largePhoto)
  await preview.evaluate((image) => image.decode())
  assert.ok((await preview.boundingBox()).width > (await profilePhoto.boundingBox()).width)
  assert.equal(await profile.getByRole('button', { name: 'Whisper', exact: true }).count(), 0)
  await profile.getByRole('button', { name: 'Close Pond-Racer', exact: true }).click()

  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('Hi @POND--old, welcome')
  await draft.press('Home')
  for (let i = 0; i < 'Hi @POND-'.length; i++) await draft.press('ArrowRight')
  await draft.pressSequentially('r')
  await page.getByRole('option', { name: '@pond-racer', exact: true }).click()
  assert.equal(await copyDraft(draft), 'Hi @pond-racer, welcome')
}
