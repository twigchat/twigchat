import assert from 'node:assert/strict'
import { copyDraft, copySelection } from './draft-clipboard.mjs'
import { room } from './timeline.mjs'

export async function verifyUnicodeEmoji(page, platform) {
  const kick = platform === 'Kick'
  if (kick) await page.getByRole('button', { name: 'Open sunset Kick chat', exact: true }).click()
  else await room(page, 'pond').click()
  if (kick) {
    await page.getByRole('button', { name: 'Open Account' }).click()
    await page.getByRole('button', { name: 'Kick accounts', exact: true }).click()
    await page.getByRole('button', { name: 'Copy sign-in link' }).click()
    await page.getByRole('button', { name: 'Sign out @kick-viewer' }).waitFor()
    await page.getByRole('button', { name: 'Close Kick accounts' }).click()
  }
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const smiley = page.getByRole('button', { name: 'Open emotes' })
  const picker = page.getByRole('dialog', { name: 'Emotes' })
  const filter = picker.getByRole('searchbox')
  const group = picker.getByRole('region', { name: 'Emoji', exact: true })
  const heading = group.getByRole('button', { name: 'Emoji', exact: true })

  await draft.fill('hello there!')
  await draft.press('Home')
  await draft.press('Control+ArrowRight')
  for (let i = 0; i < 5; i++) await draft.press('Shift+ArrowRight')
  assert.equal(await copySelection(draft), 'there')
  await smiley.click()
  await heading.waitFor()
  assert.equal(await heading.getAttribute('aria-expanded'), 'false')
  assert.equal(await group.locator('.tiles button').count(), 0)
  assert.equal(await picker.locator('section').last().getAttribute('aria-label'), 'Emoji')
  await heading.press('Space')
  assert.ok((await group.locator('.tiles button').count()) > 3900)
  await heading.press('Space')

  // Names stay English. Search also accepts keywords and glyphs.
  await filter.fill('POLAND')
  const poland = group.getByRole('button', { name: 'flag: Poland', exact: true })
  assert.equal(await heading.getAttribute('aria-expanded'), 'true')
  assert.equal(await poland.innerText(), '🇵🇱')
  const bounds = await picker.boundingBox()
  const viewport = page.viewportSize()
  assert.ok(bounds.x >= 0 && bounds.y >= 0)
  assert.ok(
    bounds.x + bounds.width <= viewport.width && bounds.y + bounds.height <= viewport.height,
  )
  await poland.focus()
  await page.keyboard.press('Enter')
  assert.equal(await copyDraft(draft), 'hello 🇵🇱!')
  await draft.press('Control+z')
  assert.equal(await draft.innerText(), 'hello there!')
  assert.equal(await copySelection(draft), 'there')

  // Insert at a collapsed caret, preserve the complete subdivision flag sequence and undo it.
  await draft.press('End')
  await smiley.click()
  await filter.fill('England')
  await group.getByRole('button', { name: 'flag: England', exact: true }).click()
  const england = '🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}'
  assert.equal(await copyDraft(draft), 'hello there!' + england)
  await draft.press('Control+z')
  assert.equal(await draft.innerText(), 'hello there!')

  await draft.fill('')
  await smiley.click()
  await filter.fill('wave')
  await group.getByRole('button', { name: 'waving hand: medium skin tone', exact: true }).click()
  await smiley.click()
  await filter.fill('happy')
  await group.getByRole('button', { name: 'grinning face', exact: true }).click()
  assert.equal(await copyDraft(draft), '👋🏽😀')
  assert.equal(await draft.locator('img').count(), 0)

  await draft.press('End')
  await smiley.click()
  await filter.fill('🇵🇱')
  await poland.click()
  const text = '👋🏽😀🇵🇱'
  assert.equal(await copyDraft(draft), text)
  await page.evaluate(() => {
    window.sendReplay = async (args) => {
      window.emojiSend = args
      return {
        kind: 'accepted',
        id: 'emoji-sent',
        senderId: 'emoji-viewer',
        senderName: 'EmojiViewer',
        text: args.text,
      }
    }
  })
  await page.getByRole('button', { name: 'Send message' }).click()
  await page.locator('[data-message-id="emoji-sent"]').waitFor()
  assert.equal(await page.evaluate(() => window.emojiSend.text), text)
  assert.equal(await draft.innerText(), '')
  assert.ok((await page.locator('[data-message-id="emoji-sent"]').innerText()).includes(text))
}
