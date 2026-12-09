import assert from 'node:assert/strict'
import { room } from './timeline.mjs'

export async function verifyChatStatistics(page) {
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'pond').click()
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.at(-1) === 'pond')
  await room(page, 'fern').click()
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.at(-1) === 'fern')
  await page.getByRole('button', { name: 'Open notepad' }).click()
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.at(-1) === null)
  await page.getByRole('button', { name: 'Close Notepad' }).click()
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.at(-1) === 'fern')
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.at(-1) === null)
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.at(-1) === 'fern')
  await page.getByRole('button', { name: 'Open Account' }).click()
  await page.waitForFunction(() => window.chatReplay.chatFocusChanges.at(-1) === null)
  assert.deepEqual(await page.evaluate(() => window.chatReplay.chatFocusChanges), [
    null,
    'pond',
    'fern',
    null,
    'fern',
    null,
    'fern',
    null,
  ])
  await page.getByRole('button', { name: 'Statistics', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Statistics' })
  await dialog.getByText('No messages recorded in the last 7 days.').waitFor()
  await dialog.getByText('No emotes recorded yet.').waitFor()
  await dialog.getByText('No focused chat time recorded yet.').waitFor()
  const period = dialog.getByRole('combobox', { name: 'Message activity' })
  await period.selectOption('2026-11')
  await dialog.getByRole('table', { name: '0 messages sent' }).waitFor()
  await period.selectOption('week')

  await page.evaluate(() => {
    const days = [10, 5, 0, 2, 1, 0, 4].map((count, offset) => ({
      date: '2026-11-' + (29 - offset),
      count,
    }))
    window.statisticsReplay = {
      focusedTime: {
        byChannel: { 51: { login: 'pond', ms: 5_400_000 }, 72: { login: 'fern', ms: 300_000 } },
        earlierMs: 0,
      },
      days,
      messagesByDay: {
        ...Object.fromEntries(days.filter((day) => day.count).map((day) => [day.date, day.count])),
        '2024-02-29': 12345,
      },
      favoriteEmotes: [
        { name: 'A' + 'longEmoteName'.repeat(9), count: 1400 },
        { name: 'Kappa', count: 20 },
        { name: 'Okayeg', count: 8 },
        { name: 'Keepo', count: 3 },
        { name: 'Wave', count: 1 },
      ],
    }
  })
  await dialog.getByRole('button', { name: 'Refresh' }).click()
  const focused = dialog.getByRole('table', { name: 'Time in focused chats (all time)' })
  await focused.getByRole('row', { name: '#pond 1 h 30 min' }).waitFor()
  await focused.getByRole('row', { name: '#fern 5 min' }).waitFor()
  const days = dialog.getByRole('table', { name: 'Messages sent (last 7 days)' })
  await days.getByRole('rowheader', { name: 'Today' }).waitFor()
  assert.deepEqual(await days.locator('.count').allTextContents(), [
    '10',
    '5',
    '0',
    '2',
    '1',
    '0',
    '4',
  ])
  const widths = await days
    .locator('.bar')
    .evaluateAll((bars) => bars.map((bar) => bar.getBoundingClientRect().width))
  assert.ok(widths[0] > 0 && Math.abs(widths[1] * 2 - widths[0]) < 1)
  assert.equal(widths[2], 0)
  await period.selectOption('2026-11')
  const current = dialog.getByRole('table', { name: '22 messages sent' })
  await current.waitFor()
  assert.equal(
    await current.locator('time[aria-current="date"]').getAttribute('datetime'),
    '2026-11-29',
  )
  assert.equal(await current.locator('td:has([datetime="2026-11-27"]) .count').innerText(), '0')
  assert.equal(await current.locator('td:has([datetime="2026-11-30"]) .count').count(), 0)
  await period.selectOption('2024-02')
  const leapCount = await page.evaluate(() => new Intl.NumberFormat().format(12345))
  const leap = dialog.getByRole('table', { name: leapCount + ' messages sent' })
  await leap.waitFor()
  assert.equal(await leap.locator('time').count(), 29)
  assert.equal(
    await leap.locator('td:has([datetime="2024-02-29"])').evaluate((cell) => cell.cellIndex),
    3,
  )
  assert.equal(await leap.locator('.active .count').textContent(), leapCount)
  assert.ok(await leap.evaluate((table) => table.scrollWidth <= table.clientWidth))
  const favorites = dialog.getByRole('table', { name: 'Most-used emotes (all time)' })
  await favorites.getByRole('rowheader', { name: 'Wave', exact: true }).scrollIntoViewIfNeeded()
  assert.equal(await favorites.getByRole('row').count(), 5)
  assert.ok(await dialog.evaluate((element) => element.scrollWidth <= element.clientWidth))
  await page.keyboard.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
}
