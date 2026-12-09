import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

function buttonColors(button) {
  return button.evaluate((element) => {
    const { backgroundColor, borderTopColor, color } = getComputedStyle(element)
    return { backgroundColor, borderTopColor, color }
  })
}

export async function verifyPlatformAccountPopups(page) {
  const button = (name) => page.getByRole('button', { name, exact: true })
  async function measure(platform, expectedControls) {
    const dialog = page.getByRole('dialog', { name: `${platform} accounts` })
    const controls = dialog.getByRole('button')
    const labels = await controls.evaluateAll((buttons) =>
      buttons.map((button) => button.getAttribute('aria-label') || button.textContent.trim()),
    )
    assert.deepEqual(labels, expectedControls)
    const bounds = await dialog.boundingBox()
    const viewport = page.viewportSize()
    assert.ok(bounds.x >= 0 && bounds.y >= 0)
    assert.ok(
      bounds.x + bounds.width <= viewport.width && bounds.y + bounds.height <= viewport.height,
    )
    assert.ok(await dialog.getByRole('button', { name: 'Copy sign-in link' }).isVisible())
  }

  async function measureAccountStates(platform, login) {
    await button('Open Account').click()
    await button(`${platform} accounts`).click()
    const close = `Close ${platform} accounts`
    const phone = platform === 'Twitch' ? ['QR sign-in'] : []
    const copy = 'Copy sign-in link'
    if (platform === 'Twitch') await button(`Remove @${login}`).click()
    await page.getByText(`No saved ${platform} accounts.`, { exact: true }).waitFor()
    await measure(platform, [close, copy, ...phone])
    if (platform === 'Twitch') {
      const qrSignIn = button('QR sign-in')
      await page.mouse.move(0, 0)
      const readyColors = await buttonColors(qrSignIn)
      await page.evaluate(() => {
        window.holdPhoneConsent = true
      })
      await qrSignIn.click()
      const qr = page.getByRole('img', { name: 'Twitch phone sign-in QR code' })
      await qr.waitFor()
      assert.ok(await qrSignIn.isDisabled())
      assert.deepEqual(await buttonColors(qrSignIn), readyColors)
      await qr.scrollIntoViewIfNeeded()
      const bounds = await qr.boundingBox()
      assert.ok(bounds.width >= 145 && bounds.height === bounds.width)
      assert.ok(await page.getByText('ABCDEFGH', { exact: true }).isVisible())
      await page.evaluate(() => window.finishPhoneConsent())
    } else {
      await button(copy).click()
    }
    await button(`Sign out @${login}`).click()
    const switchTo = `Switch to @${login}`
    await button(switchTo).waitFor()
    await measure(platform, [close, switchTo, `Remove @${login}`, copy, ...phone])
    await page.keyboard.press('Escape')
    await button(close).waitFor({ state: 'detached' })
  }
  await measureAccountStates('Twitch', 'viewer')
  await measureAccountStates('Kick', 'kick-viewer')
  await button('Open Account').click()
  for (const [platform, color] of [
    ['Twitch', 'rgb(145, 70, 255)'],
    ['Kick', 'rgb(83, 252, 24)'],
  ]) {
    const identity = page.locator('.account-identity').filter({ hasText: `${platform} account` })
    assert.match(await identity.innerText(), /Signed out/)
    const avatar = identity.locator(':scope > :first-child')
    assert.equal(
      await avatar.evaluate((element) => getComputedStyle(element).backgroundColor),
      color,
    )
  }
}

export async function verifySavedAccounts(page) {
  const button = (name) => page.getByRole('button', { name, exact: true })
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const accounts = async () => {
    await button('Open Account').click()
    await button('Twitch accounts').click()
  }
  await room(page, 'pond').click()
  await draft.fill('draft across viewers')
  await accounts()
  await page.evaluate(() => {
    window.nextConsentViewer = { id: '2', login: 'brook' }
  })
  await button('Copy sign-in link').click()
  await button('Switch to @viewer').waitFor()
  await button('Close Twitch accounts').click()
  assert.equal(await draft.innerText(), 'draft across viewers')
  await button('Send message').click()
  const row = page.locator('[data-message-id="sent-1"]')
  await row.waitFor()
  assert.match(await row.innerText(), /brook/)

  await accounts()
  await page.mouse.move(0, 0)
  const savedAccountButtons = [
    button('Switch to @viewer'),
    button('Sign out @brook'),
    button('Remove @viewer'),
  ]
  const readyColors = await Promise.all(savedAccountButtons.map(buttonColors))
  await page.evaluate(() => {
    window.holdClipboardConsent = true
  })
  await button('Copy sign-in link').click()
  await page.waitForFunction(() => typeof window.finishClipboardConsent === 'function')
  const disabled = await Promise.all(savedAccountButtons.map((control) => control.isDisabled()))
  assert.ok(disabled.every(Boolean))
  assert.deepEqual(await Promise.all(savedAccountButtons.map(buttonColors)), readyColors)
  await page.evaluate(() => window.finishClipboardConsent())

  await button('Switch to @viewer').click()
  await button('Switch to @brook').waitFor()
  await button('Sign out @viewer').click()
  await button('Switch to @viewer').waitFor()
  await button('Switch to @brook').click()
  await button('Remove @viewer').click()
  await button('Switch to @viewer').waitFor({ state: 'detached' })
  assert.ok(await button('Sign out @brook').isVisible())
  await button('Close Twitch accounts').click()
  await room(page, 'fern').waitFor()
  assert.match(await row.innerText(), /brook/)
}
