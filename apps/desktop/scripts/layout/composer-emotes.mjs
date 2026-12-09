import assert from 'node:assert/strict'
import { assertPixels, room } from './timeline.mjs'
import { pasteText } from './draft-clipboard.mjs'

export async function verifyComposerCompletion(page) {
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const send = page.getByRole('button', { name: 'Send message' })
  const image = draft.getByRole('img', { name: '4House' })
  await page.route('**/replay/*-house.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  await page.evaluate(() => window.chatReplay.signOut())

  for (const login of ['pond', 'fern']) {
    await room(page, login).click()
    await draft.fill('hello 4ho everyone')
    await draft.press('Home')
    for (let i = 0; i < 'hello 4ho'.length; i++) await draft.press('ArrowRight')
    await draft.press('Tab')
    assert.equal(await image.getAttribute('src'), `/replay/${login}-house.svg`)
    assertPixels((await image.boundingBox()).height, 33.6)
    await page.keyboard.type('!')
    assert.equal(await send.isDisabled(), true)
    assert.equal(await page.locator('[data-tooltip="Draft character count"]').innerText(), '23')
    if (login === 'fern') {
      await draft.press('End')
      await page.keyboard.type('?')
    }
  }

  await room(page, 'pond').click()
  assert.equal(await image.getAttribute('src'), '/replay/pond-house.svg')
  await page.evaluate(() => window.chatReplay.signIn())
  await send.click()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [
    { login: 'pond', text: 'hello 4House ! everyone' },
  ])
  assert.ok(await page.locator('[data-tooltip="Draft character count"]').isHidden())
  await room(page, 'fern').click()
  assert.equal(await image.getAttribute('src'), '/replay/fern-house.svg')
  assert.equal(await page.locator('[data-tooltip="Draft character count"]').innerText(), '24')
  assert.deepEqual(await page.evaluate(() => [...window.chatReplay.catalogueReads].sort()), [
    '51',
    '72',
    'global',
  ])
}

export async function verifyTypedNames(page) {
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const send = page.getByRole('button', { name: 'Send message' })
  const image = draft.getByRole('img', { name: '4House' })
  const count = page.locator('[data-tooltip="Draft character count"]')
  await page.route('**/replay/pond-house.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg"/>',
    }),
  )

  await draft.fill('4House')
  assert.equal(await image.count(), 0)
  await draft.press('X')
  await draft.press('Space')
  assert.equal(await draft.innerText(), '4HouseX ')
  await draft.press('Backspace')
  await draft.press('Tab')
  assert.equal(await draft.evaluate((field) => document.activeElement === field), true)

  await draft.fill('4Houseeveryone')
  await draft.press('Home')
  for (let i = 0; i < '4House'.length; i++) await draft.press('ArrowRight')
  await draft.press('Space')
  assert.equal(await image.count(), 1, 'inserting a space finishes the preceding word')
  await send.click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), '4House everyone')

  await draft.fill('4House')
  await draft.press('Space')
  await image.waitFor()
  assert.equal(await count.innerText(), '7')
  await draft.press('Shift+Enter')
  assert.equal(await count.innerText(), '8')
  await page.keyboard.insertText('🐸')
  await send.click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), '4House \n🐸')

  await draft.fill('4ho')
  await draft.press('Tab')
  await page.keyboard.type('4ho')
  await draft.press('Tab')
  assert.equal(await image.count(), 2)
  assert.equal(await draft.evaluate((field) => document.activeElement === field), true)

  await draft.fill('🐸'.repeat(493) + ' 4ho')
  await draft.press('Tab')
  assert.equal(await count.innerText(), '500')
  assert.equal(await send.isEnabled(), true)
  await draft.press('Tab')
  assert.equal(await draft.evaluate((field) => document.activeElement === field), true)
  await draft.focus()
  await draft.press('End')
  await page.keyboard.type('!')
  assert.equal(await count.innerText(), '502')
  assert.equal(await send.isEnabled(), true)
}

export async function verifyPastedWhitespace(page) {
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const count = page.locator('[data-tooltip="Draft character count"]')
  const send = page.getByRole('button', { name: 'Send message' })

  for (const text of ['\n', 'pond\n\nfern\n', 'a'.repeat(499) + '\n']) {
    await draft.fill('')
    await draft.focus()
    await pasteText(draft, text)
    assert.equal(await count.innerText(), `${text.length}`)
    if (text.trim()) {
      await send.click()
      assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), text)
    }
  }
}
