import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export function betterTtvFixture() {
  const art = (id) => ({
    id,
    src: 'https://cdn.betterttv.net/emote/' + id + '/1x',
    width: 28,
    height: 28,
  })
  window.betterTtvReplay = {
    global: { SourPls: art('global') },
    51: { SourPls: art('pond'), Koi: art('shadowed') },
    72: { FernJam: art('fern') },
  }
}

export async function verifyBetterTtv(page) {
  const picker = page.getByRole('button', { name: 'Open emotes' })
  const group = page.getByRole('region', { name: 'BetterTTV' })
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await picker.click()
  assert.equal(await group.locator('.tiles button').count(), 1)
  await group.getByRole('button', { name: 'SourPls' }).click()
  const image = draft.getByRole('img', { name: 'SourPls' })
  assert.equal(await image.getAttribute('src'), 'https://cdn.betterttv.net/emote/pond/1x')
  await image.hover()
  assert.equal(await page.getByRole('tooltip').innerText(), 'SourPls\nBetterTTV\n28 × 28')

  await room(page, 'fern').click()
  await picker.click()
  assert.deepEqual(
    await group
      .locator('.tiles button')
      .evaluateAll((buttons) => buttons.map((b) => b.getAttribute('aria-label'))),
    ['FernJam', 'SourPls'],
  )
  await page.keyboard.press('Escape')
  await draft.fill('Sour')
  await draft.press('Tab')
  assert.equal(await image.getAttribute('src'), 'https://cdn.betterttv.net/emote/global/1x')
  await page.evaluate(() => window.chatReplay.signIn())
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [
    { login: 'fern', text: 'SourPls' },
  ])
}
