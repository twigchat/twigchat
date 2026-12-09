import assert from 'node:assert/strict'
import { assertStablePaint } from './chat-paint-stability.mjs'
import { layout, placeRow, timeline } from './timeline.mjs'

export function stabilityFixture() {
  window.kickChatReplay = true
  window.extraJoinedChannels = [['107', 'sunset', 'kick']]
  window.avatarReplay = {
    read(ids) {
      return {
        avatars: Object.fromEntries(
          ids.filter((id) => id === '777').map((id) => [id, '/replay/stable-28.svg']),
        ),
      }
    },
  }
}

export async function stabilityArtwork(page) {
  await page.route('**/replay/stable-*.svg', (route) => {
    const width = Number(/stable-(\d+)/.exec(route.request().url())[1])
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="28"><rect width="100%" height="100%" fill="#507090"/><circle cx="12" cy="12" r="7" fill="#e0a060"/></svg>`,
    })
  })
}

export async function verifyChatStability(page, login) {
  await page.mouse.move(5, 5)
  await stabilityArtwork(page)
  await page.evaluate((login) => {
    window.publishStabilityMessage = (i) => {
      const fragments = [
        { kind: 'text', text: `Message ${i}. Over the bridge. ` },
        ...Array.from({ length: 1 + (i % 9) }, (_, n) => [
          {
            kind: 'emote',
            text: 'Wave',
            src: `/replay/stable-${[28, 70, 19][(i + n) % 3]}.svg`,
            ...(i < 60 ? { width: [28, 70, 19][(i + n) % 3], height: 28 } : {}),
          },
          { kind: 'text', text: ' ' },
        ]).flat(),
      ]
      window.chatReplay.publish(login, {
        kind: 'message',
        id: `stable-${i}`,
        senderId: '777',
        senderName: 'River',
        senderAvatarUrl: '/replay/stable-28.svg',
        badges: ['moderator/1'],
        kickBadges: [{ kind: 'moderator', text: 'Moderator' }],
        timestamp: '2026-12-09T10:00:00Z',
        text: fragments.map((fragment) => fragment.text).join(''),
        fragments,
      })
    }
    for (let i = 0; i < 60; i++) window.publishStabilityMessage(i)
  }, login)
  await timeline(page).locator('[data-message-id="stable-59"]').waitFor()
  await placeRow(page, 'stable-40', -4)
  await page.evaluate(async () => {
    const bounds = document.querySelector('.timeline').getBoundingClientRect()
    await Promise.all(
      [...document.querySelectorAll('.timeline img')]
        .filter((image) => {
          const box = image.getBoundingClientRect()
          return box.bottom > bounds.top && box.top < bounds.bottom
        })
        .map((image) => image.decode().catch(() => {})),
    )
  })
  await layout(page)

  const trace = await assertStablePaint(page, page.locator('[data-message-id="stable-41"]'), () =>
    timeline(page).evaluate(async (view) => {
      const row = view.querySelector('[data-message-id="stable-41"]')
      const targets = [
        row,
        row.querySelector('p'),
        row.querySelector('.sender'),
        row.querySelector('time'),
        row.querySelector('.profile-photo'),
      ].filter(Boolean)
      const tops = () => targets.map((target) => target.getBoundingClientRect().top)
      const baseline = tops()
      const samples = []
      const frame = async () => {
        await new Promise(requestAnimationFrame)
        samples.push(tops().map((top, index) => top - baseline[index]))
      }
      for (let i = 60; i < 102; i += 7) {
        for (let n = 0; n < 7; n++) window.publishStabilityMessage(i + n)
        await frame()
      }
      // A queued row's identity can require a second presentation window.
      let quietFrames = 0
      for (let i = 0; i < 240 && quietFrames < 15; i++) {
        await frame()
        const tail = view.querySelector('[data-message-id="stable-101"]')
        quietFrames = tail && !tail.classList.contains('preparing') ? quietFrames + 1 : 0
      }
      if (quietFrames < 15)
        throw new Error('the measured burst did not reach the rendered timeline')

      return { baseline, samples }
    }),
  )
  const movement = Math.max(...trace.samples.flat().map(Math.abs))
  assert.ok(movement < 0.1, `stationary message parts moved ${movement} CSS pixels`)
}
