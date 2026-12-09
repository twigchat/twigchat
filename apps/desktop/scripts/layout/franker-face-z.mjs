import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export function ffzFixture() {
  const art = (id) => ({
    id,
    src: 'https://cdn.frankerfacez.com/emote/' + id + '/1',
    width: 32,
    height: 28,
  })
  window.betterTtvReplay = { global: { BTWave: art('better-wave') } }
  window.frankerFaceZReplay = {
    global: {
      FFZDance: art('global'),
      BTWave: art('shadowed'),
      SecretDance: { ...art('hidden'), hidden: true },
    },
    51: { FFZDance: art('pond'), Koi: art('also-shadowed') },
  }
}

export async function verifyFfz(page) {
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await page.getByRole('button', { name: 'Open emotes' }).click()
  const group = page.getByRole('region', { name: 'FrankerFaceZ' })
  assert.deepEqual(
    await group
      .locator('.tiles button')
      .evaluateAll((buttons) => buttons.map((button) => button.getAttribute('aria-label'))),
    ['FFZDance'],
  )
  await group.getByRole('button', { name: 'FFZDance' }).click()
  const image = draft.getByRole('img', { name: 'FFZDance' })
  assert.equal(await image.getAttribute('src'), 'https://cdn.frankerfacez.com/emote/pond/1')
  await room(page, 'fern').click()
  await draft.fill('FFZD')
  await draft.press('Tab')
  assert.equal(await image.getAttribute('src'), 'https://cdn.frankerfacez.com/emote/global/1')
  await page.evaluate(() => window.chatReplay.signIn())
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [
    { login: 'fern', text: 'FFZDance' },
  ])
}
