import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export async function verifyChatReplies(page) {
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const send = page.getByRole('button', { name: 'Send message' })
  const cancel = page.getByRole('button', { name: 'Close reply thread' })
  const selected = page.locator('[data-message-id="question"]')
  const answer = '🐸  On my way'
  const question = 'Who is coming downstream?'

  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await page.getByRole('button', { name: 'Dismiss notification' }).click()
  await page.evaluate(
    (text) =>
      window.chatReplay.publish('pond', {
        kind: 'message',
        id: 'question',
        senderId: '11',
        senderName: 'Fern',
        text,
        timestamp: '2026-11-28T18:30:00Z',
        replyParent: { id: 'root', senderName: 'River'.repeat(12), text: 'Meet by the bridge' },
      }),
    question,
  )
  const context = selected.locator('.reply-context')
  await context.waitFor()
  const sender = await selected.locator('strong').boundingBox()
  const stamp = await selected.locator('time').boundingBox()
  const reply = await context.boundingBox()
  assert.ok(sender.y < stamp.y + stamp.height && stamp.y < sender.y + sender.height)
  assert.ok(reply.y < stamp.y + stamp.height && stamp.y < reply.y + reply.height)
  assert.ok(
    await context.evaluate(
      (el) => el.scrollWidth > el.clientWidth && getComputedStyle(el).textOverflow === 'ellipsis',
    ),
  )
  await draft.fill(answer)
  await selected.hover()
  await selected.getByRole('button', { name: "Reply to Fern's message" }).click()
  assert.ok(await draft.evaluate((field) => field === document.activeElement))
  assert.ok(await send.isDisabled())
  await cancel.click()
  assert.equal(await draft.textContent(), answer)
  await selected.hover()
  await selected.locator('[data-tooltip="Reply"]').focus()
  await page.keyboard.press('Enter')

  await room(page, 'fern').click()
  assert.ok(await cancel.isHidden())
  assert.equal(await draft.textContent(), '')
  await page.evaluate(() => window.chatReplay.signIn())
  await room(page, 'pond').click()
  const thread = page.getByRole('region', { name: 'Reply thread' })
  await thread.getByText('Replying to Fern', { exact: true }).waitFor()
  await thread.getByText(question).waitFor()
  assert.equal(await draft.textContent(), answer)
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  await send.click()
  await thread.getByText(answer, { exact: true }).waitFor()
  assert.equal(await draft.textContent(), '')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [
    { login: 'pond', text: answer, replyParentMessageId: 'question' },
  ])
  await page.locator('.timeline [data-message-id="sent-1"]').getByText('Replying to Fern').waitFor()
  await draft.fill('One more reply')
  await send.click()
  await cancel.click()
  await draft.fill('Back in main chat')
  await send.click()
  assert.deepEqual(
    await page.evaluate(() =>
      window.chatReplay.sends.slice(1).map((s) => s.replyParentMessageId ?? null),
    ),
    ['question', null],
  )
}
