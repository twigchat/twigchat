import assert from 'node:assert/strict'
import { room } from './timeline.mjs'
import { copyDraft, copySelection, pasteText } from './draft-clipboard.mjs'

async function openComposer(page) {
  await page.route('**/replay/K*.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  await room(page, 'pond').click()

  return page.getByRole('textbox', { name: 'Message draft' })
}

export async function verifyEmoteCycling(page) {
  await page.clock.install()
  const draft = await openComposer(page)
  const strip = page.getByRole('listbox', { name: 'Emote suggestions' })
  await draft.fill('hello k everyone')
  await draft.press('Home')
  for (let i = 0; i < 7; i++) await draft.press('ArrowRight')

  for (const [key, name] of [
    ['Tab', 'Kappa'],
    ['Tab', 'Keepo'],
    ['Shift+Tab', 'Kappa'],
    ['Shift+Tab', 'Koi'],
  ]) {
    await page.keyboard.press(key)
    assert.ok(await strip.isVisible(), 'several matches open a strip above the draft')
    const option = strip.getByRole('option', { selected: true })
    assert.equal(await option.getAttribute('aria-label'), name)
    assert.equal(await draft.getAttribute('aria-activedescendant'), await option.getAttribute('id'))
    assert.ok(await draft.getByRole('img', { name, exact: true }).isVisible())
    assert.ok(await draft.evaluate((field) => document.activeElement === field))
    assert.ok(await page.getByText(name, { exact: true }).isVisible())
  }

  const stripBox = await strip.boundingBox()
  const draftBox = await draft.boundingBox()
  assert.ok(stripBox.y + stripBox.height <= draftBox.y)
  assert.ok(stripBox.x >= 0 && stripBox.x + stripBox.width <= page.viewportSize().width)
  await page.keyboard.press('ArrowRight')
  await strip.waitFor({ state: 'hidden' })
  await page.keyboard.type('!')
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(
    await page.evaluate(() => window.chatReplay.sends.at(-1).text),
    'hello Koi !everyone',
  )

  await draft.fill('riv')
  await draft.press('Tab')
  await draft.press('Shift+Tab')
  const list = await strip.boundingBox()
  const selected = await strip.getByRole('option', { selected: true }).boundingBox()
  assert.ok(await strip.evaluate((list) => list.scrollWidth > list.clientWidth))
  assert.ok(selected.x >= list.x && selected.x + selected.width <= list.x + list.width + 1)
  assert.ok(list.x + list.width <= page.viewportSize().width)

  const completed = await strip.getByRole('option', { selected: true }).getAttribute('aria-label')
  await draft.press('Control+Shift')
  await strip.waitFor({ state: 'hidden' })
  assert.ok(await draft.getByRole('img', { name: completed, exact: true }).isVisible())
  assert.ok(await draft.evaluate((field) => document.activeElement === field))

  await draft.fill('')
  await pasteText(draft, 'k\nx')
  await draft.press('Control+Home')
  await draft.press('ArrowRight')
  await draft.press('Tab')
  assert.ok(await strip.isVisible(), 'the next line starts a new word')
  await page.getByRole('button', { name: 'Send message' }).click()
  await strip.waitFor({ state: 'hidden' })
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), 'Kappa\nx')

  await page.evaluate(() => {
    window.rankingReplay = {
      send: () =>
        new Promise((resolve) => {
          window.releaseEmoteSend = resolve
        }),
    }
  })
  for (const key of ['Enter', 'Control+Enter']) {
    await page.clock.fastForward(1100)
    await draft.fill('k')
    await draft.press('End')
    await draft.press('Tab')
    const name = await strip.getByRole('option', { selected: true }).getAttribute('aria-label')
    const sentCount = await page.evaluate(() => window.chatReplay.sends.length)
    await draft.press(key)
    await strip.waitFor({ state: 'hidden' })
    assert.equal(await page.evaluate(() => window.chatReplay.sends.length), sentCount + 1)
    assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), name)
    await page.evaluate(() =>
      window.releaseEmoteSend({ kind: 'rejected', reason: 'Replay refusal' }),
    )
    await page.getByText('Replay refusal', { exact: true }).waitFor()
    if (key === 'Enter') assert.equal(await draft.textContent(), '')
    else await draft.getByRole('img', { name, exact: true }).waitFor()
    assert.ok(await strip.isHidden())
  }
}

export async function verifyEmoteComposition(page) {
  const draft = await openComposer(page)
  await draft.fill('hello ')
  const ime = await page.context().newCDPSession(page)
  await ime.send('Input.imeSetComposition', { text: 'Kappa', selectionStart: 5, selectionEnd: 5 })
  const nativeKeys = await draft.evaluate((field) =>
    ['Tab', ' '].every((key) =>
      field.dispatchEvent(
        new KeyboardEvent('keydown', {
          key,
          isComposing: true,
          bubbles: true,
          cancelable: true,
        }),
      ),
    ),
  )
  assert.ok(nativeKeys)
  assert.equal(await draft.getByRole('img').count(), 0)
  await ime.send('Input.insertText', { text: '河童' })
  await ime.detach()
  await page.keyboard.type(' k')
  await page.keyboard.press('Tab')
  assert.ok(await draft.getByRole('img', { name: 'Kappa' }).isVisible())
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), 'hello 河童 Kappa')
}

export async function verifyEmoteUndo(page) {
  const draft = await openComposer(page)
  const count = page.locator('[data-tooltip="Draft character count"]')
  await draft.fill('hello k everyone')
  await draft.press('Home')
  for (let i = 0; i < 7; i++) await draft.press('ArrowRight')
  await draft.press('Tab')
  await draft.press('Tab')
  await draft.press('Control+z')
  assert.equal(await draft.innerText(), 'hello k everyone')
  assert.ok(await draft.evaluate(() => getSelection().isCollapsed))
  await page.keyboard.type('!')
  assert.equal(await draft.innerText(), 'hello k! everyone')

  await draft.fill('Kappa')
  await draft.press('Space')
  await draft.press('Backspace')
  assert.equal(await count.innerText(), '5')
  await draft.press('Backspace')
  assert.ok(await count.isHidden())
  await draft.press('Control+z')
  assert.ok(await draft.getByRole('img', { name: 'Kappa' }).isVisible())
  assert.equal(await count.innerText(), '5')
}

export async function verifyEmoteClipboard(page) {
  const draft = await openComposer(page)
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'emote-copy',
      senderId: 'river',
      senderName: 'River',
      timestamp: '2026-11-28T18:30:00Z',
      text: 'hey  Kappa 😄',
    }),
  )
  await page.getByRole('button', { name: "Copy River's message to draft" }).click()
  assert.ok(await draft.getByRole('img', { name: 'Kappa' }).isVisible())
  assert.equal(await copyDraft(draft), 'hey  Kappa 😄')

  // Select the emote, keeping both spaces before it and the emoji after it.
  await draft.press('Home')
  for (let i = 0; i < 5; i++) await draft.press('ArrowRight')
  await draft.press('Shift+ArrowRight')
  assert.equal(await copySelection(draft), 'Kappa')
  await pasteText(draft, 'Koi  Keepo')
  assert.equal(await draft.getByRole('img').count(), 2)
  await draft.press('Control+z')
  assert.ok(await draft.getByRole('img', { name: 'Kappa' }).isVisible())
  await draft.press('Control+y')
  assert.equal(await copyDraft(draft), 'hey  Koi  Keepo 😄')
  assert.equal(await page.locator('[data-tooltip="Draft character count"]').innerText(), '17')
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), 'hey  Koi  Keepo 😄')

  const multiline = '\n<em>  Kappa\n\nKeepo 😄\n'
  await draft.focus()
  await pasteText(draft, multiline)
  assert.equal(await draft.getByRole('img').count(), 2)
  assert.equal(await copyDraft(draft), multiline)
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), multiline)

  await draft.focus()
  await pasteText(draft, 'Kappa\n')
  await page.keyboard.type('!')
  assert.equal(await copyDraft(draft), 'Kappa\n!')
}
