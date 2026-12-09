import assert from 'node:assert/strict'
import { room } from './timeline.mjs'
import { copyDraft, pasteText } from './draft-clipboard.mjs'

export async function verifyNotepad(page) {
  await page.route('**/replay/*-house.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const button = (name) => page.getByRole('button', { name, exact: true })
  const notepad = button('Open notepad')
  const dialog = page.getByRole('dialog', { name: 'Notepad' })
  const close = button('Close Notepad')
  const snippet = '🐸  4House\n<3 !gg'
  const save = async (command) => {
    await dialog.getByLabel('Command', { exact: true }).fill(command === '!xd' ? 'xd' : command)
    await button('Save').click()
    await button(command).waitFor()
  }

  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await draft.focus()
  await pasteText(draft, snippet)
  await notepad.click()
  await button('Save from chatbox').click()
  assert.equal(await dialog.getByLabel('Text', { exact: true }).inputValue(), snippet)
  await save('!xd')

  for (const [command, text] of [
    ['!gg', 'good game'],
    ['!ggwp', 'well played'],
  ]) {
    await button('Add').click()
    await dialog.getByLabel('Text', { exact: true }).fill(text)
    await save(command)
  }
  await close.click()
  await room(page, 'fern').click()
  await draft.pressSequentially('hey !xd')
  assert.equal(await copyDraft(draft), 'hey ' + snippet)
  assert.match(await draft.getByRole('img', { name: '4House' }).getAttribute('src'), /fern-house/)
  await draft.press('Control+z')
  assert.equal(await copyDraft(draft), 'hey !xd')

  await draft.pressSequentially('!gg')
  assert.equal(await draft.textContent(), '!gg')
  await draft.press('Space')
  assert.equal(await copyDraft(draft), 'good game ')
  await draft.pressSequentially('!ggwp')
  assert.equal(await copyDraft(draft), 'well played')
  await pasteText(draft, 'hello.!xd?')
  assert.equal(await copyDraft(draft), 'hello.!xd?')
  await draft.press('End')
  await draft.press('ArrowLeft')
  for (let i = 0; i < 3; i++) await draft.press('Shift+ArrowLeft')
  await notepad.click()
  await button('!xd').click()
  assert.equal(await copyDraft(draft), 'hello.' + snippet + '?')
  await draft.press('Control+z')
  assert.equal(await copyDraft(draft), 'hello.!xd?')
  await page.evaluate(() => window.chatReplay.signIn())
  assert.equal(await copyDraft(draft), 'hello.!xd?')
  await draft.pressSequentially('hello.!xd?')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [])
  await button('Send message').click()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [
    { login: 'fern', text: 'hello.' + snippet + '?' },
  ])

  await page.reload()
  await room(page, 'pond').click()
  await draft.pressSequentially('!xd')
  assert.equal(await copyDraft(draft), snippet)
  await notepad.click()
  const remove = button('Remove !xd')
  assert.equal(
    await remove.evaluate((el) => getComputedStyle(el).backgroundColor),
    'rgba(0, 0, 0, 0)',
  )
  await remove.click()
  await button('!xd').waitFor({ state: 'hidden' })
  await close.click()
  await draft.pressSequentially('!xd')
  assert.equal(await copyDraft(draft), '!xd')
}
