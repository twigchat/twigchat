import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export async function verifyChatCommands(page) {
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const options = page.getByRole('listbox', { name: 'Chat commands' })
  const composer = page.getByRole('region', { name: 'Message composer' })
  const notice = page.getByRole('complementary', { name: 'Chat notification' })

  await draft.fill('/')
  await options.waitFor()
  assert.equal(await options.getByRole('option').count(), 5)
  await draft.press('Escape')
  await options.waitFor({ state: 'hidden' })
  await composer.getByRole('button', { name: 'Send message' }).click()
  await options.waitFor()
  await draft.press('c')
  assert.equal(await options.getByRole('option').count(), 1)
  await draft.press('Tab')
  assert.equal((await draft.innerText()).trim(), '/color')
  await draft.press('Control+Enter')
  await notice.getByText("@viewer's Twitch name color is #00FF00.").waitFor()
  assert.equal(await draft.innerText(), '')

  await draft.fill('/')
  await draft.press('ArrowDown')
  await draft.press('Enter')
  await draft.pressSequentially('blue')
  await composer.getByRole('button', { name: 'Send message' }).click()
  await notice.getByText("@viewer's Twitch name color is blue.").waitFor()
  const requests = await page.evaluate(() => window.chatReplay.colorRequests)
  assert.deepEqual(
    requests.map(({ viewerId, color }) => [viewerId, color]),
    [
      ['1', null],
      ['1', 'blue'],
    ],
  )

  await draft.fill('/typo do not post')
  await draft.press('Control+Enter')
  await notice.getByText("/typo isn't supported in Twigchat.", { exact: false }).waitFor()
  assert.equal(await draft.innerText(), '/typo do not post')

  await page.evaluate(() => {
    window.pendingColor = new Promise((resolve) => {
      window.finishColor = resolve
    })
  })
  await draft.fill('/color green')
  await draft.press('Control+Enter')
  await draft.press('Control+Enter')
  await page.waitForFunction(() => window.chatReplay.colorRequests.length === 3)
  await draft.fill('next message')
  await page.evaluate(() => window.finishColor('green'))
  assert.equal(await draft.innerText(), 'next message')
  assert.equal(await notice.count(), 0)

  await page.evaluate(() => {
    window.pendingColor = new Promise((resolve) => {
      window.finishColor = resolve
    })
  })
  await draft.fill('/color')
  await draft.press('Control+Enter')
  await page.waitForFunction(() => window.chatReplay.colorRequests.length === 4)
  await page.evaluate(() => window.chatReplay.signIn({ id: '9', login: 'another' }))
  await page.getByRole('button', { name: 'Send message' }).waitFor()
  await page.evaluate(() => window.finishColor('#FF0000'))
  assert.equal(await draft.innerText(), '/color')
  assert.equal(await notice.count(), 0)

  await page.evaluate(() => window.chatReplay.signOut())
  assert.ok(await notice.getByRole('button', { name: 'Sign in to send' }).isVisible())
  await draft.fill('/color')
  await draft.press('Control+Enter')
  await notice.getByText('Sign in to Twitch to use /color.').waitFor()
  assert.equal(await page.evaluate(() => window.chatReplay.colorRequests.length), 4)
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [])

  await draft.fill('/help')
  await draft.press('Control+Enter')
  await notice.getByRole('status').filter({ hasText: '/me message' }).waitFor()
  await draft.fill('/user @pond_guest')
  await draft.press('Control+Enter')
  const profile = page.getByRole('dialog', { name: 'pond_guest' })
  await profile.waitFor()
  await profile.getByRole('button', { name: 'Close' }).click()
  assert.equal(await draft.innerText(), '')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [])

  await page.evaluate(() => window.chatReplay.signIn({ id: '1', login: 'viewer' }))
  await draft.fill('/m')
  await options.getByRole('option', { name: '/me message (send an action)' }).waitFor()
  await draft.press('Tab')
  await draft.pressSequentially('something')
  await draft.press('Enter')
  await page.waitForFunction(() => window.chatReplay.sends.length === 1)
  assert.equal(await page.evaluate(() => window.chatReplay.sends[0].text), '/me something')
  assert.equal(await draft.innerText(), '')
}
