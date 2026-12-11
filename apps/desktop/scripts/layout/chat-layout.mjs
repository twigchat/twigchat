import { startReplay } from './replay-server.mjs'
import { copyDraft } from './draft-clipboard.mjs'
import { verifyUnicodeEmoji } from './unicode-emoji.mjs'
import assert from 'node:assert/strict'
import { after, before, describe, test } from 'node:test'
import { verifyGoLiveNotifications, verifyStreamDetails } from './stream-details.mjs'
import { verifyStreamPlayer } from './stream-player.mjs'
import { verifyLeaveWhisper, verifyWhispers } from './whispers.mjs'
import { verifyChatCommands } from './chat-commands.mjs'
import { verifyActionColorsAndToasts } from './chat-feedback.mjs'
import { verifyChatGifs } from './chat-gifs.mjs'
import { verifyNotepad } from './notepad.mjs'
import { verifyChatReplies } from './chat-replies.mjs'
import { verifyChatterProfile } from './chatter-profile.mjs'
import { verifyHoldToSend } from './hold-to-send.mjs'
import { verifyChatMentions, verifyKickMentions } from './chat-mentions.mjs'
import { betterTtvFixture, verifyBetterTtv } from './better-ttv.mjs'
import { ffzFixture, verifyFfz } from './franker-face-z.mjs'
import { verifyMentionSounds } from './mention-sounds.mjs'
import { themeColor, verifyChatAppearance } from './chat-appearance.mjs'
import { verifyChatFilters } from './chat-filters.mjs'
import { verifyChatStatistics } from './chat-statistics.mjs'
import { verifyPlatformAccountPopups, verifySavedAccounts } from './saved-accounts.mjs'
import { verifyLocalSlowMode } from './local-slow-mode.mjs'
import { badgeFixture, verifyChatBadges } from './chat-badges.mjs'
import { avatarFixture, verifyProfileAvatars } from './profile-avatars.mjs'
import {
  largeCatalogue,
  verifyLargePicker,
  verifyPickerEditing,
  verifySelectionDuringLookup,
  verifyTwitchPicker,
} from './emote-picker.mjs'
import { rankingFixture, verifyEmoteRanking, verifyPendingEmoteSend } from './emote-ranking.mjs'
import { viewerEmoteFixture, verifyViewerEmotes } from './viewer-emotes.mjs'
import { personalSetFixture, verifyPersonalSevenTv } from './personal-seven-tv.mjs'
import { presenceFixture, verifySenderEmotes } from './sender-emotes.mjs'
import { verifyEmoteStacks } from './emote-stacks.mjs'
import { verifyBusyEmoteChat } from './busy-emote-chat.mjs'
import { stabilityFixture, verifyChatStability } from './chat-stability.mjs'
import { verifyLiveChatStability } from './live-chat-stability.mjs'
import { verifyBrowserFind } from './browser-find.mjs'
import {
  verifyEmoteResolution,
  verifyUnknownEmoteDimensions,
  verifyCompactEmoteFallback,
  verifyPickerThumbnailResolution,
} from './responsive-emotes.mjs'
import {
  verifyEmoteCycling,
  verifyEmoteUndo,
  verifyEmoteClipboard,
  verifyEmoteComposition,
} from './composer-editing.mjs'
import {
  verifyComposerCompletion,
  verifyTypedNames,
  verifyPastedWhitespace,
} from './composer-emotes.mjs'
import {
  room,
  settleChat,
  timeline,
  layout,
  messages,
  placeRow,
  assertPixels,
  assertPlace,
  assertUnread,
  assertBottom,
  firstVisibleRow,
} from './timeline.mjs'

let replay

before(async () => {
  replay = await startReplay()
})
after(async () => replay?.close())

async function openResult(page, login) {
  await page.getByRole('button', { name: 'Search chats' }).click()
  await page.getByRole('textbox', { name: 'Search Twitch channels' }).fill(login.slice(0, 2))
  await page
    .getByRole('list', { name: 'Matching Twitch channels' })
    .getByRole('button', { name: login })
    .click()
  await layout(page)
}

async function openDesktop(t, viewport, init, deviceScaleFactor = 1) {
  const context = await replay.browser.newContext({ viewport, deviceScaleFactor })
  await context.route('https://recent-messages.robotty.de/api/v2/recent-messages/**', (route) =>
    route.fulfill({ headers: { 'Access-Control-Allow-Origin': '*' }, json: { messages: [] } }),
  )
  t.after(() => context.close())
  const page = await context.newPage()
  page.on('pageerror', (error) => t.diagnostic(error.message))
  page.setDefaultTimeout(12000)
  if (init) await page.addInitScript(init)
  await page.goto(replay.url)
  await room(page, 'pond').waitFor()
  await page.evaluate(() => document.fonts.ready)

  return page
}

async function openPickerDesktop(t, viewport, init) {
  const page = await openDesktop(t, viewport, init)
  await page.route(/^https:\/\//, (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28"/>',
    }),
  )

  return page
}

for (const [login, label] of [
  ['pond', 'Open pond chat'],
  ['sunset', 'Open sunset Kick chat'],
]) {
  for (const messageLayout of ['stacked', 'inline']) {
    // Cover queued delivery and enlarged emotes at fractional scale, plus an
    // immediate compact layout. More font/scale permutations repeat the same
    // shared timeline paths; keep both platforms and message layouts here.
    for (const [fontSizePercent, density, messageQueueDelayMs, viewport] of [
      [125, 1.25, 500, { width: 500, height: 1000 }],
      [110, 1.5, 0, { width: 360, height: 420 }],
    ]) {
      async function openStabilityCase(t) {
        const page = await openDesktop(t, viewport, stabilityFixture, density)
        await page.evaluate(
          (settings) => localStorage.setItem('chatAppearance', JSON.stringify(settings)),
          {
            layout: messageLayout,
            fontSizePercent,
            messageQueueDelayMs,
            emoteSizePercent: fontSizePercent === 125 ? 150 : 100,
          },
        )
        await page.reload()
        await page.evaluate(() => document.fonts.ready)
        await page.getByRole('button', { name: label, exact: true }).click()

        return page
      }
      test(`stationary message parts in ${login} ${messageLayout} ${fontSizePercent}% ${density}x`, async (t) => {
        await verifyChatStability(await openStabilityCase(t), login)
      })
      test(`identical newest message parts in ${login} ${messageLayout} ${fontSizePercent}% ${density}x`, async (t) => {
        const page = await openStabilityCase(t)
        await verifyLiveChatStability(page, login)
      })
    }
  }
}

async function assertInstantMenu(menu) {
  const appearance = await menu.evaluate((el) => {
    const style = getComputedStyle(el)
    return [style.animationName, style.transitionDuration, style.opacity]
  })
  assert.deepEqual(appearance, ['none', '0s', '1'], 'the menu opens fully visible without motion')
}

for (const [login, label] of [
  ['pond', 'Open pond chat'],
  ['sunset', 'Open sunset Kick chat'],
]) {
  for (const messageLayout of ['stacked', 'inline']) {
    test(`browser Find keeps results in ${login} ${messageLayout}`, async (t) => {
      const page = await openDesktop(t, { width: 500, height: 1000 }, stabilityFixture, 1.25)
      await page.evaluate(
        (layout) =>
          localStorage.setItem(
            'chatAppearance',
            JSON.stringify({ layout, messageQueueDelayMs: 0 }),
          ),
        messageLayout,
      )
      await page.reload()
      await page.getByRole('button', { name: label, exact: true }).click()
      await verifyBrowserFind(page, login)
    })
  }
}

test('watch a stream and manage links alongside another chat', async (t) => {
  await verifyStreamPlayer(await openDesktop(t, { width: 500, height: 1000 }))
})

test('the caret stays at the start of the empty message draft', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.kickChatReplay = true
    window.extraJoinedChannels = [['107', 'sunset', 'kick']]
  })
  const draft = page.getByRole('textbox', { name: 'Message draft' })

  for (const name of ['Open pond chat', 'Open sunset Kick chat']) {
    await page.getByRole('button', { name, exact: true }).click()
    await draft.focus()
    const inset = await draft.evaluate((field) => {
      field.style.setProperty('caret-animation', 'manual')
      return parseFloat(getComputedStyle(field).paddingLeft)
    })
    const { x, y, height } = await draft.boundingBox()
    const clip = { x: Math.floor(x), y: Math.floor(y), width: Math.ceil(inset) + 3, height }

    for (const key of ['Backspace', 'ArrowDown']) {
      await draft.press('x')
      await draft.press(key)
      assert.equal(await draft.textContent(), '')
      const withCaret = await page.screenshot({ clip, caret: 'initial' })
      const withoutCaret = await page.screenshot({ clip, caret: 'hide' })
      assert.ok(!withCaret.equals(withoutCaret), `caret is visible at the start after ${key}`)
    }
  }
})

test('copying an older message jumps to latest and lets Enter send the draft', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 })
  await room(page, 'pond').click()
  await messages(page, 'pond', 0, 60)
  await placeRow(page, 'pond-20', 0)
  const row = page.locator('[data-message-id="pond-20"]')
  const text = await row.locator('p').textContent()
  await row.getByRole('button', { name: "Copy River's message to draft" }).click()

  await assertBottom(page)
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  assert.ok(await draft.evaluate((field) => document.activeElement === field))
  assert.equal(await draft.innerText(), text)
  assert.equal(await page.evaluate(() => window.chatReplay.sends.length), 0)
  await page.keyboard.press('Enter')
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), text)
})

test('complete hyphenated Kick mentions and open their chatter profile', async (t) => {
  await verifyKickMentions(
    await openDesktop(t, { width: 500, height: 1000 }, () => {
      window.kickChatReplay = true
      window.extraJoinedChannels = [['107', 'sunset', 'kick']]
    }),
  )
})

test('a guest opens native Kick chat, signs in to send a draft and keeps reading after sign-out', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.kickPublisherReplay = true
    window.kickStreamReplay = {
      isLive: true,
      startedAt: new Date(Date.now() - 75 * 60_000).toISOString(),
      thumbnail: 'https://web.kick.com/api/v1/channels/107/thumbnail.jpeg',
    }
  })
  const button = (name) => page.getByRole('button', { name, exact: true })
  const preview = 'https://web.kick.com/api/v1/channels/107/thumbnail.jpeg'
  await page.route('https://files.kick.com/emotes/**', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  await page.route(preview, (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"/>',
    }),
  )
  await button('Search chats').click()
  await page.getByPlaceholder('Search Kick chats').fill('sunset')
  const match = page.getByRole('list', { name: 'Matching Kick channels' }).getByRole('button')
  await match.getByText('Live', { exact: true }).waitFor()
  await match.hover()
  const tip = page.getByRole('tooltip')
  await tip.getByText('Live for 1h 15m').waitFor()
  await tip.locator('img').evaluate((image) => image.decode())
  assert.equal(await tip.locator('img').getAttribute('src'), preview)
  await match.click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.waitFor()
  await page.evaluate(() => {
    window.chatReplay.publish('sunset', {
      kind: 'kick-reception',
      reason: 'Kick returned an unsupported chat connection.',
    })
    window.chatReplay.messages('sunset', 1, 1)
  })
  const first = page.locator('[data-message-id="sunset-1"]')
  await first.waitFor()
  await button('Open emotes').click()
  const picker = page.getByRole('dialog', { name: 'Emotes' })
  const kickEmotes = picker.getByRole('region', { name: 'Kick' })
  await kickEmotes.getByRole('button', { name: 'asmonSmash' }).waitFor()
  await page.keyboard.type('emojiAngel')
  assert.equal(
    await picker.getByRole('searchbox', { name: 'Filter emotes' }).inputValue(),
    'emojiAngel',
  )
  await kickEmotes.getByRole('button', { name: 'emojiAngel' }).click()
  const draftEmote = draft.getByRole('img', { name: 'emojiAngel' })
  await draftEmote.waitFor()
  await draft.fill('hello from twigchat emoji')
  await draft.press('End')
  await draft.press('Tab')
  await draftEmote.waitFor()
  // Commit the active match so the test exercises the same draft across sign-in.
  await draft.press('Escape')
  assert.ok(await button('Send message').isDisabled())
  const composer = page.getByRole('region', { name: 'Message composer' })
  async function checkFooter() {
    assert.equal(await composer.locator('.compose-feedback').count(), 0)
    const frame = await composer.boundingBox()
    const draftBox = await composer.locator('.compose-draft').boundingBox()
    assertPixels(frame.y + frame.height, draftBox.y + draftBox.height)
  }
  await checkFooter()
  await button('Open Account').click()
  await button('Guides').click()
  const guides = page.getByRole('dialog', { name: 'Guides' })
  assert.equal(await guides.getByRole('button', { name: 'Kick connection on this PC' }).count(), 0)
  await button('Close Guides').click()
  await button('Kick accounts').click()
  const chooser = page.getByRole('dialog', { name: 'Kick accounts' })
  assert.equal(await chooser.locator('form, input, details').count(), 0)
  await button('Copy sign-in link').click()
  await button('Sign out @kick-viewer').waitFor()
  await button('Close Kick accounts').click()
  await draft.waitFor()
  await checkFooter()
  assert.equal((await copyDraft(draft)).trimEnd(), 'hello from twigchat emojiAngel')
  await button('Send message').click()
  const sent = page.locator('[data-message-id="kick-sent"]')
  await sent.waitFor()
  assert.match(await sent.innerText(), /kick-viewer/)
  assert.match(await sent.innerText(), /hello from twigchat/)
  await sent.getByRole('img', { name: 'emojiAngel' }).waitFor()
  await button('Open Account').click()
  await button('Kick accounts').click()
  await button('Sign out @kick-viewer').click()
  await button('Switch to @kick-viewer').waitFor()
  await button('Close Kick accounts').click()
  await draft.waitFor()
  await checkFooter()
  await page.evaluate(() => window.chatReplay.messages('sunset', 2, 1))
  await page.locator('[data-message-id="sunset-2"]').waitFor()
  assert.ok(await first.isVisible())
})

test('Kick rows render native emotes and the matching sender photo in stacked chat', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.kickPublisherReplay = true
    window.extraJoinedChannels = [['107', 'sunset', 'kick']]
  })
  const avatar = Promise.withResolvers()
  await page.route('**/replay/kick-artwork/*.svg', async (route) => {
    if (route.request().url().endsWith('/avatar.svg')) await avatar.promise
    await route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="72" height="32"/>',
    })
  })
  await page.getByRole('button', { name: 'Open sunset Kick chat', exact: true }).click()
  await page.evaluate(() => {
    const emotes = [
      ['41', 'FixtureWave'],
      ['42', 'FixtureWide'],
    ]
    window.chatReplay.publish('sunset', {
      kind: 'message',
      id: 'kick-art',
      senderId: '12',
      senderName: 'Fixture_Sender',
      senderAvatarUrl: '/replay/kick-artwork/avatar.svg',
      kickBadges: [{ kind: 'moderator', text: 'Moderator' }],
      timestamp: new Date().toISOString(),
      text: emotes.map(([id, name]) => '[emote:' + id + ':' + name + ']').join(''),
      fragments: emotes.map(([id, name]) => ({
        kind: 'emote',
        text: name,
        src: '/replay/kick-artwork/emote-' + id + '.svg',
      })),
    })
    window.chatReplay.publish('sunset', {
      kind: 'message',
      id: 'kick-no-photo',
      senderId: '13',
      senderName: 'Pond',
      timestamp: new Date().toISOString(),
      text: 'hello',
    })
  })
  const row = page.locator('[data-message-id="kick-art"]')
  try {
    await row.waitFor({ state: 'attached' })
    await layout(page)
    assert.equal(await row.isVisible(), false, 'the supplied Kick photo is still decoding')
  } finally {
    avatar.resolve()
  }
  const photo = row.locator('.profile-image')
  await photo.evaluate((img) => img.decode())
  assert.equal(await photo.getAttribute('src'), '/replay/kick-artwork/avatar.svg')
  assert.equal(await row.locator('.chat-badge').getAttribute('data-tooltip'), 'Moderator')
  assert.equal(
    await row
      .getByText('Moderator', { exact: true })
      .evaluate((el) => getComputedStyle(el).backgroundColor),
    await themeColor(page, '--color-accent'),
  )
  const images = row.locator('p img')
  assert.deepEqual(
    await images.evaluateAll(async (nodes) =>
      Promise.all(
        nodes.map(async (img) => {
          await img.decode()
          return [
            img.alt,
            Math.round(
              (img.getBoundingClientRect().width / img.getBoundingClientRect().height) * 100,
            ),
          ]
        }),
      ),
    ),
    [
      ['FixtureWave', 225],
      ['FixtureWide', 225],
    ],
  )
  assert.equal(await row.locator('p').innerText(), '')
  const other = page.locator('[data-message-id="kick-no-photo"]')
  await other.locator('.avatar.initial').waitFor()
  assert.equal(await other.locator('.avatar.initial').innerText(), 'P')
  assertPixels((await row.locator('p').boundingBox()).x, (await other.locator('p').boundingBox()).x)
  await row.getByRole('button', { name: 'Open profile for Fixture_Sender' }).click()
  assert.equal(
    await page.getByRole('dialog').locator('.profile-image').getAttribute('src'),
    await photo.getAttribute('src'),
  )
})

test('a sent Kick 7TV emote shows artwork on its first visible frame before the echo', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.kickPublisherReplay = true
    window.extraJoinedChannels = [['107', 'sunset', 'kick']]
    window.rankingReplay = {
      rooms: {
        107: {
          '4House': {
            id: 'house-emote',
            src: '/replay/send-low.svg',
            srcset: '/replay/send-low.svg 48w, /replay/send-high.svg 128w',
            width: 48,
            height: 48,
          },
        },
      },
    }
  })
  const upgrade = Promise.withResolvers()
  t.after(() => upgrade.resolve())
  await page.route('**/replay/send-low.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"/>',
    }),
  )
  await page.route('**/replay/send-high.svg', async (route) => {
    await upgrade.promise
    await route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"/>',
    })
  })
  await page.addStyleTag({ content: '.message { --chat-emote-height: 100px !important; }' })
  await page.getByRole('button', { name: 'Open sunset Kick chat' }).click()
  await page.getByRole('button', { name: 'Open Account' }).click()
  await page.getByRole('button', { name: 'Kick accounts', exact: true }).click()
  await page.getByRole('button', { name: 'Copy sign-in link' }).click()
  await page.getByRole('button', { name: 'Sign out @kick-viewer' }).waitFor()
  await page.getByRole('button', { name: 'Close Kick accounts' }).click()

  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('4Hou')
  await draft.press('End')
  await draft.press('Tab')
  const draftSource = await draft.getByRole('img', { name: '4House' }).evaluate(async (image) => {
    await image.decode()
    return image.currentSrc
  })
  assert.match(draftSource, /\/send-low\.svg$/)
  const upgradeStarted = page.waitForRequest('**/replay/send-high.svg')
  await page.getByRole('button', { name: 'Send message' }).click()

  const row = page.locator('[data-message-id="kick-sent"]')
  await row.waitFor()
  const firstPaint = await row.evaluate((element) => ({
    text: element.querySelector('p')?.textContent,
    image: element.querySelector('p img')?.src,
  }))
  assert.deepEqual(firstPaint, { text: '', image: draftSource })
  const art = row.getByRole('img', { name: '4House' })
  await upgradeStarted
  assert.equal(await art.evaluate((image) => image.currentSrc), draftSource)
  assert.equal(await art.evaluate((image) => image.naturalWidth), 48)
  upgrade.resolve()
  await page.waitForFunction(() =>
    document
      .querySelector('[data-message-id="kick-sent"] p img')
      ?.currentSrc.endsWith('/send-high.svg'),
  )

  await page.evaluate(() => {
    window.chatReplay.publish('sunset', {
      kind: 'message',
      id: 'kick-sent',
      senderId: '42',
      senderName: 'kick-viewer',
      timestamp: '2026-11-30T12:01:00Z',
      text: '4House',
      fragments: [{ kind: 'text', text: '4House' }],
      kickBadges: [{ kind: 'moderator', text: 'Moderator' }],
    })
  })
  await row.getByText('Moderator', { exact: true }).waitFor()
  assert.match(await art.evaluate((image) => image.currentSrc), /\/send-high\.svg$/)
})

test('a Kick membership opens its embedded broadcast and its website on the same rail', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.extraJoinedChannels = [['107', 'sunset', 'kick']]
  })
  await page.route('https://player.kick.com/**', (route) =>
    route.fulfill({ contentType: 'text/html', body: 'Kick broadcast' }),
  )
  const channel = page.getByRole('navigation').getByRole('button', { name: /open .*sunset/i })
  await channel.press('Shift+F10')
  await page.getByRole('menuitem', { name: 'Open live', exact: true }).click()
  await page.frameLocator('.stream-pane iframe').getByText('Kick broadcast').waitFor()
  const player = await page.locator('.stream-pane iframe').getAttribute('src')
  assert.equal(player, 'https://player.kick.com/sunset?autoplay=true&muted=false')
  await channel.press('Shift+F10')
  await page.getByRole('menuitem', { name: 'https://kick.com/sunset', exact: true }).click()
  await page.waitForFunction(() => window.chatReplay.linkPane?.url === 'https://kick.com/sunset')
  assert.equal(await page.evaluate(() => window.chatReplay.linkPane.viewerId), null)

  const wrapper = new URL('/stream-embed.html', page.url())
  wrapper.searchParams.set('player', player)
  await page.goto(wrapper.href)
  await page.frameLocator('iframe').getByText('Kick broadcast').waitFor()
  assert.equal(await page.locator('iframe').getAttribute('src'), player)
})

test('the separate channel menu opens at the pointer and acts on the right-clicked channel', async (t) => {
  const page = await openDesktop(
    t,
    { width: 1400, height: 800 },
    () => {
      window.replayChannelMenu = true
    },
    1.25,
  )
  await page.route('https://player.twitch.tv/**', (route) => route.fulfill({ body: 'Player' }))
  const playing = room(page, 'pond')
  const other = room(page, 'fern')
  await playing.dblclick()
  await page.locator('.stream-pane iframe').waitFor()
  await other.click({ button: 'right', position: { x: 12, y: 10 } })
  await page.waitForFunction(() => window.chatReplay.menuSession)
  const session = await page.evaluate(() => window.chatReplay.menuSession)
  assert.equal(await page.getByRole('menu').count(), 0)
  const popup = await page.context().newPage()
  await popup.goto(replay.url + '#channel-menu=' + session)
  const menu = popup.getByRole('menu', { name: 'fern chat actions' })
  await menu.waitFor()
  assert.ok(await menu.evaluate((el) => el === document.activeElement))
  assert.equal(await menu.evaluate((el) => getComputedStyle(el).outlineStyle), 'none')
  await assertInstantMenu(menu)
  const box = await other.boundingBox()
  const bounds = await menu.boundingBox()
  assert.equal(bounds.x, box.x + 12)
  assert.equal(bounds.y, box.y + 10)
  await page.waitForFunction(() => window.chatReplay.menuRects?.length === 1)
  const pixels = await page.evaluate(() => window.chatReplay.menuRects[0])
  assert.deepEqual(pixels, [
    Math.floor(bounds.x * 1.25),
    Math.floor(bounds.y * 1.25),
    Math.ceil((bounds.x + bounds.width) * 1.25),
    Math.ceil((bounds.y + bounds.height) * 1.25),
  ])
  await popup.keyboard.press('End')
  await popup.getByRole('tooltip').waitFor()
  await page.waitForFunction(() => window.chatReplay.menuRects.length === 2)
  await menu.getByRole('menuitem', { name: 'Leave chat', exact: true }).click()
  await other.waitFor({ state: 'detached' })
  await page.waitForFunction(() => window.chatReplay.menuSession === null)
  assert.equal(await playing.getAttribute('aria-current'), 'page')
  assert.equal(await page.locator('.stream-pane iframe').count(), 1)
})

test('named user scripts switch the Twitch iframe to the scripted pane', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 }, () => {
    localStorage.setItem(
      'userScripts',
      JSON.stringify([
        { name: 'Hide collapsed Twitch sidebar', enabled: true, topLevelOnly: true },
      ]),
    )
  })
  await page.getByRole('button', { name: 'Open Account' }).click()
  const scriptsButton = page.getByRole('button', { name: 'User scripts', exact: true })
  const color = (element) => element.evaluate((el) => getComputedStyle(el).color)
  assert.equal(await color(scriptsButton), await themeColor(page, '--color-text'))
  assert.equal(await color(scriptsButton.locator('.menu-chevron')), await color(scriptsButton))
  assert.equal(
    await color(scriptsButton.locator('.menu-icon')),
    await themeColor(page, '--okayeg-orange'),
  )
  assert.equal(
    await scriptsButton.evaluate((el) => el.previousElementSibling.textContent.trim()),
    'User filters',
  )
  const scripts = page.getByRole('dialog', { name: 'User scripts' })
  await scriptsButton.click()
  const defaultScript = scripts.getByRole('checkbox', { name: 'Hide collapsed Twitch sidebar' })
  assert.ok(await defaultScript.isChecked())
  const add = scripts.getByRole('button', { name: 'Add script' })
  assert.equal(
    await add.evaluate((el) => getComputedStyle(el).backgroundColor),
    await themeColor(page, '--color-accent-disabled'),
  )
  assert.equal(
    await scripts.getByRole('textbox', { name: 'Script' }).getAttribute('placeholder'),
    null,
  )
  await scripts.getByRole('textbox', { name: 'Name' }).fill('Player theme')
  const source =
    "// ==UserScript==\n// @match *://*.twitch.tv/*\n// @run-at document-start\n// ==/UserScript==\nwindow.theme = 'night'"
  await scripts.getByRole('textbox', { name: 'Script' }).fill(source)
  await scripts.getByRole('button', { name: 'Add script' }).click()
  const enabled = scripts.getByRole('checkbox', { name: 'Player theme' })
  assert.ok(await enabled.isChecked())
  assert.equal(
    await page.evaluate(() => {
      const saved = JSON.parse(localStorage.getItem('userScripts'))
      return saved.find((script) => script.name === 'Player theme').source
    }),
    source,
  )
  assert.equal(await scripts.getByRole('textbox', { name: 'Script' }).inputValue(), '')
  await page.keyboard.press('Escape')
  await scripts.waitFor({ state: 'hidden' })
  await page.setViewportSize({ width: 1460, height: 800 })
  await room(page, 'pond').dblclick()
  await page.waitForFunction(() => window.chatReplay.linkPane?.embed)
  assert.equal(await page.locator('.stream-pane iframe').count(), 0)
  const player = await page.evaluate(() => window.chatReplay.linkPane.url)
  await page.getByRole('button', { name: 'Open Account' }).click()
  await scriptsButton.click()
  await page.route('https://player.twitch.tv/**', (route) =>
    route.fulfill({ contentType: 'text/html', body: 'Test broadcast' }),
  )
  await enabled.uncheck()
  await page.locator('.stream-pane iframe').waitFor()
  await page.waitForFunction(() => window.chatReplay.linkPane === null)
  await scripts.getByRole('button', { name: 'Remove Player theme' }).click()
  assert.ok(await defaultScript.isChecked())
  await scripts.getByRole('button', { name: 'Remove Hide collapsed Twitch sidebar' }).click()
  await scripts.getByText('No saved scripts.').waitFor()

  const wrapper = new URL('/stream-embed.html', page.url())
  wrapper.searchParams.set('player', player)
  await page.goto(wrapper.href)
  await page.frameLocator('iframe').getByText('Test broadcast').waitFor()
  const iframe = page.locator('iframe')
  const params = new URL(await iframe.getAttribute('src')).searchParams
  assert.equal(params.get('parent'), wrapper.hostname)
  assert.equal(params.get('autoplay'), 'true')
  assert.equal(params.get('muted'), 'false')
  assert.deepEqual(await iframe.boundingBox(), { x: 0, y: 0, width: 1460, height: 800 })
})

test('a transient window resize preserves the playing document and viewer volume', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await page.route('https://player.twitch.tv/**', (route) =>
    route.fulfill({ contentType: 'text/html', body: '<video muted></video>' }),
  )
  await room(page, 'pond').dblclick()
  await page.setViewportSize({ width: 1400, height: 800 })
  const media = page.frameLocator('.stream-pane iframe').locator('video')
  await media.evaluate((video) => {
    video.muted = false
  })
  await page.setViewportSize({ width: 360, height: 420 })
  await layout(page)
  await page.setViewportSize({ width: 1400, height: 800 })
  assert.equal(
    await media.evaluate((video) => video.muted),
    false,
    'the same unmuted player survives',
  )
})

test('sidebar hover leaves the Twitch player unobscured', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await page.route('https://player.twitch.tv/**', (route) => route.fulfill({ body: 'Player' }))
  await room(page, 'pond').dblclick()
  await page.locator('.workspace.watching').waitFor()
  await page.setViewportSize({ width: 1400, height: 800 })
  const player = page.locator('.stream-pane iframe')
  await player.hover()
  await player.evaluate((frame) => {
    window.playerVisibility = []
    new IntersectionObserver(([entry]) => window.playerVisibility.push(entry.isVisible), {
      trackVisibility: true,
      delay: 100,
    }).observe(frame)
  })
  await page.waitForFunction(() => window.playerVisibility.at(-1) === true)
  await page.evaluate(() => {
    window.playerVisibility = [true]
  })
  await room(page, 'pond').hover()
  async function checkAnchor() {
    const channel = room(page, 'pond')
    await channel.hover()
    await page.waitForFunction(() =>
      window.chatReplay.sidebarTooltip?.label.startsWith('pond on the river'),
    )
    const tip = await page.evaluate(() => window.chatReplay.sidebarTooltip)
    const icon = await channel.boundingBox()
    assert.equal(tip.x, Math.round(icon.x + icon.width + 6))
    assert.equal(tip.y, Math.round(icon.y))
    assert.ok(tip.label.includes('Live for 1h 15m'))
    assert.ok(tip.width > 0 && tip.height > 0)
    assert.equal(await page.getByRole('tooltip').count(), 0)
  }
  await checkAnchor()
  await player.evaluate((frame) => frame.contentWindow.focus())
  await layout(page)
  assert.ok(
    await page.evaluate(() => window.chatReplay.sidebarTooltip),
    'moving focus into the player leaves a stationary hover intact',
  )
  await page.waitForTimeout(300)
  assert.deepEqual(
    await page.evaluate(() => window.playerVisibility),
    [true],
    'painted tooltip leaves the full player visible',
  )
  await page.setViewportSize({ width: 800, height: 820 })
  await layout(page)
  const stacked = await player.boundingBox()
  await checkAnchor()
  await page.getByRole('button', { name: 'Minimize', exact: true }).hover()
  await page.waitForTimeout(300)
  assert.equal(await page.evaluate(() => window.chatReplay.sidebarTooltip), null)
  assert.ok((await page.getByRole('tooltip').boundingBox()).y >= stacked.y + stacked.height)
  assert.equal(await page.evaluate(() => window.playerVisibility.at(-1)), true)
})

test('chat follows new messages after a viewport clamp without reader input', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  await messages(page, 'pond', 0, 60)
  await assertBottom(page)
  await timeline(page).evaluate((view) => {
    // Two layouts before the queued scroll event, as when restoring the window.
    const previous = view.clientHeight
    view.style.height = previous + 200 + 'px'
    if (view.clientHeight <= previous) throw new Error('Expected the timeline to expand')
    view.style.removeProperty('height')
  })
  await layout(page)
  await messages(page, 'pond', 60)
  assert.equal(await page.getByRole('button', { name: 'Jump to latest' }).count(), 0)
  await assertBottom(page)
})

async function openScrollReplay(t, viewport, channelLabel) {
  const page = await openDesktop(
    t,
    viewport,
    () => {
      window.kickChatReplay = true
      window.extraJoinedChannels = [['107', 'sunset', 'kick']]
      localStorage.setItem(
        'chatAppearance',
        JSON.stringify({ messageQueueDelayMs: 0, fontSizePercent: 110 }),
      )
    },
    1.25,
  )
  await page.getByRole('button', { name: channelLabel, exact: true }).click()

  return page
}

for (const [login, channelLabel, viewport] of [
  ['pond', 'Open pond chat', { width: 500, height: 1000 }],
  ['sunset', 'Open sunset Kick chat', { width: 360, height: 420 }],
]) {
  test(`keyboard and native scrollbar enter history in ${login}`, async (t) => {
    const page = await openScrollReplay(t, viewport, channelLabel)
    await messages(page, login, 0, 100)
    const chat = timeline(page)
    const jump = page.getByRole('button', { name: 'Jump to latest' })
    await chat.press('PageUp')
    await jump.waitFor()
    await page.waitForTimeout(500)
    await chat.press('End')
    await layout(page)
    await assertBottom(page)

    const bounds = await chat.boundingBox()
    const x = bounds.x + bounds.width - 3
    await page.mouse.click(x, bounds.y + bounds.height / 2)
    await jump.waitFor()
    await page.waitForTimeout(500)
    const before = await firstVisibleRow(page)
    await messages(page, login, 100, 8)
    await assertPlace(page, before.id, before.offset)
    await chat.press('End')
    await layout(page)
    await assertBottom(page)
  })

  test(`upward scrolling keeps moving during live traffic in ${login}`, async (t) => {
    const page = await openScrollReplay(t, viewport, channelLabel)
    await messages(page, login, 0, 100)
    const id = `${login}-70`
    await placeRow(page, id, -4)

    const distance = await timeline(page).evaluate(
      async (view, { login, id }) => {
        const row = view.querySelector(`[data-message-id="${id}"]`)
        const top = () => row.getBoundingClientRect().top
        const start = top()
        const frame = () => new Promise(requestAnimationFrame)

        view.scrollBy({ top: -420, behavior: 'smooth' })
        for (let i = 0; i < 30 && top() === start; i++) await frame()
        window.chatReplay.messages(login, 100, 8)
        for (let i = 0; i < 50; i++) await frame()

        return top() - start
      },
      { login, id },
    )

    assert.ok(Math.abs(distance - 420) <= 1, `upward scroll moved ${distance} of 420 pixels`)
  })

  test(`wheel scrolling preserves the same movement after ${login} history rolls over`, async (t) => {
    const page = await openScrollReplay(t, viewport, channelLabel)
    const chat = timeline(page)
    const id = `${login}-270`
    await messages(page, login, 0, 300)
    await placeRow(page, id, -7)
    const bounds = await chat.boundingBox()
    const cdp = await page.context().newCDPSession(page)
    const wheel = () =>
      cdp.send('Input.synthesizeScrollGesture', {
        x: bounds.x + bounds.width / 2,
        y: bounds.y + bounds.height / 2,
        yDistance: 660,
        speed: 500,
        gestureSourceType: 'mouse',
      })
    const top = () =>
      chat.locator(`[data-message-id="${id}"]`).evaluate((row) => row.getBoundingClientRect().top)
    const start = await top()
    await wheel()
    await layout(page)
    const quietDistance = (await top()) - start
    await placeRow(page, id, -7)
    await messages(page, login, 300, 300)
    const burstStart = await top()
    const burst = chat.evaluate(
      async (view, { login, id }) => {
        const row = view.querySelector(`[data-message-id="${id}"]`)
        const trace = []
        const frame = () => new Promise(requestAnimationFrame)
        const start = row.getBoundingClientRect().top

        for (let i = 0; i < 30 && row.getBoundingClientRect().top === start; i++) await frame()
        for (let i = 0; i < 36; i++) {
          window.chatReplay.messages(login, 600 + i * 7, 7)
          window.chatReplay.deleteMessage(login, `${login}-${250 + i}`)
          await frame()
          await frame()
          trace.push(row.getBoundingClientRect().top - start)
        }
        return trace
      },
      { login, id },
    )
    const [trace] = await Promise.all([burst, wheel()])
    await layout(page)
    const busyDistance = (await top()) - burstStart
    assert.ok(quietDistance > 600, `quiet wheel traveled ${quietDistance}px`)
    assert.ok(
      Math.abs(busyDistance - quietDistance) <= 2,
      `busy wheel traveled ${busyDistance}px instead of ${quietDistance}px, trace ${trace.join(', ')}`,
    )
    assert.ok(
      trace.every((distance, i) => i === 0 || distance >= trace[i - 1] - 1),
      `wheel moved backward: ${trace.join(', ')}`,
    )
  })
}

test('a mention opens the named profile even before that user speaks', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await page.route('https://bestlogs.lurkology.com/**', (route) =>
    route.fulfill({ json: { availableLogs: [] } }),
  )
  await room(page, 'pond').click()
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'hi',
      senderId: '9',
      senderName: 'Brook',
      text: 'Hello @Other!',
      timestamp: new Date().toISOString(),
    }),
  )
  await page.getByRole('button', { name: '@Other' }).click()
  const card = page.getByRole('dialog', { name: 'other' })
  await card.getByText('Twitch ID 20').waitFor()
  await card.getByText('Profile by login').waitFor()
})

for (const viewport of [
  { width: 360, height: 420 },
  { width: 500, height: 1000 },
]) {
  test(`read a chatter profile and browse history at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatterProfile(await openDesktop(t, viewport))
  })
}

test('an emote tooltip stays open through retention rollover until wheel scrolling', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 }, undefined, 1.25)
  await page.route('**/replay/wave.gif', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28"/>',
    }),
  )
  await room(page, 'pond').click()
  await messages(page, 'pond', 0, 150)
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'observed',
      senderId: 'river',
      senderName: 'River',
      timestamp: new Date().toISOString(),
      text: 'Hello Wave',
      fragments: [
        { kind: 'text', text: 'Hello ' },
        { kind: 'emote', text: 'Wave', width: 28, height: 28, src: '/replay/wave.gif' },
      ],
    }),
  )
  await messages(page, 'pond', 151, 149)
  await placeRow(page, 'pond-148', -4)
  const observed = page.locator('[data-message-id="observed"]')
  const positions = () =>
    observed
      .locator('strong, time, p, img')
      .evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect().top))
  const start = await positions()
  assert.ok(start.length >= 4)
  await observed.getByRole('img', { name: 'Wave' }).hover()
  const tooltip = page.getByRole('tooltip')
  await tooltip.waitFor()
  for (let i = 300; i < 303; i++) {
    await messages(page, 'pond', i)
    assert.deepEqual(await positions(), start, `position after arrival ${i}`)
    assert.equal(await tooltip.isVisible(), true)
  }
  await placeRow(page, 'pond-180', -4)
  assert.ok(await tooltip.isVisible())
  await page.mouse.wheel(0, -25)
  await tooltip.waitFor({ state: 'hidden' })
  assert.equal(await tooltip.isVisible(), false)
})

for (const [percent, density, expected] of [
  [50, 1, 1],
  [150, 1, 2],
  [150, 1.5, 3],
  [300, 2, 4],
]) {
  test(`responsive emotes at ${percent}% emote size and ${density}× display scale`, async (t) => {
    const page = await openDesktop(t, { width: 500, height: 800 }, undefined, density)
    await verifyEmoteResolution(page, percent, expected)
  })
}

test('a responsive timeline emote learns its proportions and upgrades in place when enlarged', async (t) => {
  await verifyUnknownEmoteDimensions(await openDesktop(t, { width: 500, height: 800 }))
})

test('a failed responsive emote tier retries the compact artwork', async (t) => {
  await verifyCompactEmoteFallback(await openDesktop(t, { width: 500, height: 800 }))
})

test('a responsive picker thumbnail stays small with the chat font at 300%', async (t) => {
  const page = await openPickerDesktop(t, { width: 500, height: 800 }, () => {
    localStorage.setItem(
      'chatAppearance',
      JSON.stringify({ layout: 'inline', emoteSizePercent: 300 }),
    )
  })
  await verifyPickerThumbnailResolution(page)
})

test('hover loads the large emote preview and the draft keeps its text baseline', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  const urls = []
  await page.route('https://cdn.7tv.app/**', (route) => {
    urls.push(route.request().url())
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="70" height="28"/>',
    })
  })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('hello Wide')
  await draft.press('End')
  const baseline = () =>
    draft.evaluate((el) => {
      const r = document.createRange()
      r.setStart(el.firstChild, 0)
      r.setEnd(el.firstChild, 1)
      return r.getBoundingClientRect().top
    })
  const before = await baseline()
  await draft.press('Space')
  const image = draft.getByRole('img', { name: 'Wide' })
  await image.waitFor()
  assert.equal(await baseline(), before)
  assert.ok(!urls.some((url) => url.endsWith('4x.webp')))
  await image.hover()
  const preview = page.getByRole('tooltip').locator('img')
  await preview.waitFor()
  assert.equal(await preview.getAttribute('src'), 'https://cdn.7tv.app/emote/wide/4x.webp')
  assert.equal(await image.getAttribute('src'), 'https://cdn.7tv.app/emote/wide/1x.webp')
})

test('a long reply stays on one metadata line in compact inline chat', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 }, () => {
    localStorage.setItem(
      'chatAppearance',
      JSON.stringify({
        layout: 'inline',
        showAvatars: false,
        repeatIntervalMs: 1500,
        fontSizePercent: 125,
      }),
    )
  })
  await verifyChatReplies(page)
})

test('a live duration advances while the sidebar tooltip stays open', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  const channel = room(page, 'pond')
  const started = Date.parse(await channel.getAttribute('data-tooltip-started-at'))
  await page.clock.install({ time: new Date(started + 75 * 60_000 + 59_000) })
  await channel.hover()
  const tip = page.getByRole('tooltip')
  await tip.getByText('Live for 1h 15m', { exact: true }).waitFor()
  await page.clock.fastForward(1100)
  await tip.getByText('Live for 1h 16m', { exact: true }).waitFor()
  await room(page, 'fern').hover()
  assert.equal(await tip.getByText(/Live for/).count(), 0)
})

test('one emote tile owns its tooltip across the padding and artwork', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await page.route('**/replay/wave.gif', (route) =>
    route.fulfill({
      contentType: 'image/gif',
      body: Buffer.from('R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7', 'base64'),
    }),
  )
  await room(page, 'pond').click()
  await page.getByRole('button', { name: 'Open emotes' }).click()
  const tile = page.getByRole('dialog').getByRole('button', { name: 'Wave', exact: true })
  await tile.hover({ position: { x: 2, y: 2 } })
  const tip = page.getByRole('tooltip')
  await tip.waitFor()
  const card = await tip.elementHandle()
  const box = await tip.boundingBox()
  for (let i = 0; i < 3; i++) {
    await tile.locator('img').hover()
    assert.equal(await tile.getAttribute('aria-describedby'), 'twigchat-tooltip')
    assert.deepEqual(await tip.boundingBox(), box)
    await tile.hover({ position: { x: 2, y: 2 } })
    assert.ok(await card.evaluate((el) => el.isConnected))
  }
})

test('right press dismisses the channel tooltip once and gives the menu priority', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  const channel = room(page, 'fern')
  await channel.hover()
  await page.getByRole('tooltip').waitFor()
  await channel.evaluate((el) => {
    window.tipReopens = 0
    new MutationObserver((records) => {
      for (const change of records) {
        if (!change.oldValue) window.tipReopens++
      }
    }).observe(el, {
      attributes: true,
      attributeOldValue: true,
      attributeFilter: ['aria-describedby'],
    })
  })
  await page.mouse.down({ button: 'right' })
  await layout(page)
  assert.equal(
    await channel.getAttribute('aria-describedby'),
    null,
    'mouse focus cannot reopen the pressed tooltip',
  )
  await page.mouse.up({ button: 'right' })
  const menu = page.getByRole('menu')
  await menu.waitFor()
  await assertInstantMenu(menu)
  assert.equal(await page.evaluate(() => window.tipReopens), 0)
  await room(page, 'pond').hover()
  assert.equal(await page.getByRole('tooltip').count(), 0)
  await page.keyboard.press('End')
  const preference = menu.getByRole('menuitemcheckbox').last()
  assert.equal(await preference.getAttribute('aria-describedby'), 'twigchat-tooltip')
  await page.keyboard.press('Escape')
  await menu.waitFor({ state: 'hidden' })
  assert.equal(await page.getByRole('tooltip').count(), 0)
})

test('sidebar tooltip stays open during chat traffic', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  await messages(page, 'pond', 0, 60)
  await room(page, 'fern').hover()
  const tip = page.getByRole('tooltip')
  await tip.waitFor()
  const label = await tip.textContent()
  const initial = await tip.elementHandle()
  await room(page, 'fern').click()
  assert.equal(
    await initial.evaluate((el) => el.isConnected),
    true,
    'left click keeps the same tooltip',
  )
  await messages(page, 'pond', 60, 3)
  assert.equal(await tip.isVisible(), true)
  assert.equal(await tip.textContent(), label)
})

test('moving chat cannot open or dismiss an emote tooltip under a still pointer', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await page.route('**/replay/hover-emote.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  await room(page, 'pond').click()
  await messages(page, 'pond', 0, 20)
  const publish = async (id, name) => {
    await page.evaluate(
      ({ id, name }) => {
        window.chatReplay.publish('pond', {
          kind: 'message',
          id,
          senderId: 'fixture',
          senderName: 'Fern',
          timestamp: new Date().toISOString(),
          text: name,
          fragments: [{ kind: 'emote', text: name, src: '/replay/hover-emote.svg' }],
        })
      },
      { id, name },
    )
    const emote = page.getByRole('img', { name, exact: true })
    await emote.waitFor()
    await layout(page)
    return emote
  }
  const first = await publish('hover-one', 'FirstWave')
  const point = await first.boundingBox()
  const x = point.x + point.width / 2
  const y = point.y + point.height / 2
  await page.mouse.move(x, y)
  const tip = page.getByRole('tooltip')
  await tip.getByText('FirstWave').waitFor()
  const second = await publish('hover-two', 'SecondWave')
  assert.ok(
    await second.evaluate((el, point) => document.elementFromPoint(point.x, point.y) === el, {
      x,
      y,
    }),
  )
  assert.equal(await tip.locator('span').first().innerText(), 'FirstWave')
  await page.keyboard.press('Escape')
  const third = await publish('hover-three', 'ThirdWave')
  assert.ok(
    await third.evaluate((el, point) => document.elementFromPoint(point.x, point.y) === el, {
      x,
      y,
    }),
  )
  assert.equal(await tip.count(), 0)
  await page.mouse.move(x + 1, y)
  await tip.getByText('ThirdWave').waitFor()
  await page.mouse.move(10, 10)
  assert.equal(await tip.count(), 0)
})

test('the composer recalls confirmed sends and restores the current draft', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  for (const text of ['First message', 'First message', 'Second message']) {
    await draft.fill(text)
    await draft.press('Enter')
    await page.waitForFunction(
      () => document.querySelector('[aria-label="Message draft"]')?.textContent === '',
    )
  }
  await draft.fill('Unsent draft')
  for (const [key, text] of [
    ['ArrowUp', 'Second message'],
    ['ArrowUp', 'First message'],
    ['ArrowUp', 'First message'],
    ['ArrowUp', 'First message'],
    ['ArrowDown', 'Second message'],
  ]) {
    await draft.press(key)
    assert.equal(await draft.innerText(), text)
  }
  await page.keyboard.down('ArrowDown')
  assert.equal(await draft.innerText(), 'Unsent draft')
  await page.keyboard.down('ArrowDown')
  await page.keyboard.up('ArrowDown')
  assert.equal(await draft.innerText(), 'Unsent draft')
  await draft.press('ArrowDown')
  assert.equal(await draft.textContent(), '')

  await draft.press('ArrowUp')
  await draft.press('!')
  assert.equal(await draft.innerText(), 'Second message!')
  await room(page, 'fern').click()
  await draft.press('ArrowUp')
  assert.equal(await draft.innerText(), '')
})

test('Down clears a fresh draft after the last line', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('Never sent')
  await draft.press('ArrowDown')
  assert.equal(await draft.textContent(), '')
  await draft.press('Control+z')
  assert.equal(await draft.innerText(), 'Never sent')

  await draft.fill('First line')
  await draft.press('Shift+Enter')
  await draft.pressSequentially('Second line')
  await draft.press('Control+Home')
  await draft.press('ArrowDown')
  assert.equal(await draft.innerText(), 'First line\nSecond line')
  await draft.press('ArrowDown')
  assert.equal(await draft.textContent(), '')
})

for (const platform of ['twitch', 'kick']) {
  test(`${platform} held sends continue through errors and toasts`, async (t) => {
    const page = await openDesktop(t, { width: 360, height: 420 }, () => {
      window.kickPublisherReplay = true
      window.extraJoinedChannels = [['107', 'sunset', 'kick']]
    })
    if (platform === 'kick') {
      await page.getByRole('button', { name: 'Open Account' }).click()
      await page.getByRole('button', { name: 'Kick accounts', exact: true }).click()
      await page.getByRole('button', { name: 'Copy sign-in link' }).click()
      await page.getByRole('button', { name: 'Sign out @kick-viewer' }).waitFor()
      await page.getByRole('button', { name: 'Close Kick accounts' }).click()
    }
    await page
      .getByRole('button', {
        name: platform === 'kick' ? 'Open sunset Kick chat' : 'Open pond chat',
        exact: true,
      })
      .click()
    await page.evaluate(() => {
      window.sendAttempts = []
      window.sendReplay = (args) => {
        const count = window.sendAttempts.push(args.text)
        switch (count % 4) {
          case 1:
            return { kind: 'dropped' }
          case 2:
            return { kind: 'held', reason: 'Held by moderation.' }
          case 3:
            throw new Error('Connection interrupted')
          default:
            return {
              kind: 'accepted',
              id: `repeat-${count}`,
              senderId: args.viewerId ?? '1',
              senderName: 'PondKeeper',
              text: args.text,
            }
        }
      }
    })
    const draft = page.getByRole('textbox', { name: 'Message draft' })
    const send = page.getByRole('button', { name: 'Send message' })
    const attempts = () => page.evaluate(() => window.sendAttempts)
    const toast = page.getByRole('complementary', { name: 'Chat notification' })
    const start = Date.now()
    await page.clock.install({ time: start })
    await page.clock.pauseAt(start + 60_000)

    for (const gesture of ['keys', 'button']) {
      await draft.fill('keep sending')
      const before = (await attempts()).length
      if (gesture === 'keys') {
        await page.keyboard.down('Control')
        await page.keyboard.down('Enter')
      } else {
        await send.hover()
        await page.mouse.down()
      }
      await page.clock.fastForward(500)
      assert.equal((await attempts()).length, before + 1)
      assert.equal(await toast.count(), 0, 'the generic failure stays hidden')
      await page.clock.fastForward(1600)
      assert.equal((await attempts()).length, before + 2)
      assert.match(await toast.innerText(), /Held by moderation/)
      await page.clock.fastForward(1600)
      assert.equal((await attempts()).length, before + 3, 'a visible toast does not end the hold')
      await page.clock.fastForward(1600)
      assert.equal((await attempts()).length, before + 4, 'sending resumes after a request error')
      assert.equal(await draft.textContent(), 'keep sending')
      if (gesture === 'keys') {
        await page.keyboard.up('Enter')
        await page.keyboard.up('Control')
      } else await page.mouse.up()
      await page.clock.fastForward(3000)
      assert.equal((await attempts()).length, before + 4)
    }
    await draft.press('Enter')
    assert.equal((await attempts()).length, 9)
    assert.equal(await draft.textContent(), '', 'a failed ordinary send stays cleared')
    assert.equal(await toast.count(), 0)
    await page.evaluate(() => {
      window.sendReplay = (args) => {
        window.sendAttempts.push(args.text)
        return { kind: 'permission-denied', reason: 'Permission denied.' }
      }
    })
    for (const gesture of ['keys', 'button']) {
      await draft.fill('keep this draft')
      const before = (await attempts()).length
      if (gesture === 'keys') {
        await page.keyboard.down('Control')
        await page.keyboard.down('Enter')
      } else {
        await send.hover()
        await page.mouse.down()
      }
      await page.clock.fastForward(5000)
      assert.equal((await attempts()).length, before + 1, 'permission denial ends the hold')
      assert.equal(await draft.textContent(), 'keep this draft')
      assert.equal(await draft.getAttribute('aria-readonly'), 'false')
      assert.match(await toast.innerText(), /Permission denied/)
      if (gesture === 'keys') {
        await page.keyboard.up('Enter')
        await page.keyboard.up('Control')
      } else await page.mouse.up()
    }
  })
}

test('holding Ctrl+Enter resumes after the Twitch send cooldown', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const notice = page.getByRole('status').filter({ hasText: /Twitch chat rate limit/ })
  const sent = () => page.evaluate(() => window.chatReplay.sends.map((entry) => entry.text))

  await draft.fill('First message')
  const start = Date.now()
  await page.clock.install({ time: start })
  await page.clock.pauseAt(start + 60_000)
  await draft.press('Enter')
  await draft.fill('Repeated message')
  await page.keyboard.down('Control')
  await page.keyboard.down('Enter')
  await page.clock.fastForward(500)
  assert.ok(await notice.isVisible())
  assert.deepEqual(await sent(), ['First message'])

  await page.clock.fastForward(1600)
  assert.deepEqual(await sent(), ['First message', 'Repeated message'])
  assert.equal(await notice.count(), 0)
  assert.equal(await draft.textContent(), 'Repeated message')

  await page.keyboard.up('Enter')
  await page.keyboard.up('Control')
  await page.clock.fastForward(3000)
  assert.deepEqual(await sent(), ['First message', 'Repeated message'])
})

test('a fresh Ctrl+Enter tap can retry after a Twitch repeat-send cooldown', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const sent = () => page.evaluate(() => window.chatReplay.sends.map((entry) => entry.text))
  const start = Date.now()
  await page.clock.install({ time: start })
  await page.clock.pauseAt(start + 60_000)
  await draft.fill('First message')
  await draft.press('Enter')
  await draft.fill('Second message')
  await page.keyboard.down('Control')
  await page.keyboard.down('Enter')
  await page.clock.fastForward(500)
  await page.keyboard.up('Enter')
  await page.keyboard.up('Control')
  await page
    .getByRole('status')
    .filter({ hasText: /Twitch chat rate limit/ })
    .waitFor()

  await draft.press('Control+Enter')

  assert.deepEqual(await sent(), ['First message', 'Second message'])
  assert.equal(await draft.textContent(), 'Second message')
})

test('the composer recalls whole multiline messages', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('Older message')
  await draft.press('Enter')
  await draft.fill('First line')
  await draft.press('Shift+Enter')
  await draft.pressSequentially('Second line')
  await draft.press('Enter')
  await draft.fill('Unsent first line')
  await draft.press('Shift+Enter')
  await draft.pressSequentially('Unsent second line')
  await draft.press('ArrowUp')
  assert.equal(await draft.innerText(), 'Unsent first line\nUnsent second line')

  for (const [key, text] of [
    ['ArrowUp', 'First line\nSecond line'],
    ['ArrowUp', 'Older message'],
    ['ArrowDown', 'First line\nSecond line'],
    ['ArrowDown', 'Unsent first line\nUnsent second line'],
  ]) {
    await draft.press(key)
    assert.equal(await copyDraft(draft), text)
  }

  const wrapped = 'A draft that wraps onto several lines. '.repeat(4).trimEnd()
  await draft.fill(wrapped)
  await draft.press('ArrowUp')
  assert.equal(await draft.innerText(), wrapped)
  await draft.press('ArrowDown')
  assert.equal(await draft.innerText(), wrapped)
  await draft.press('Control+End')
  await draft.press('ArrowDown')
  assert.equal(await draft.textContent(), '')
})

test('recent Twitch chat waits for consent and reveals one ordered batch', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 }, () => {
    localStorage.setItem('chatAppearance', JSON.stringify({ twitchRecentMessages: true }))
    window.replayKeepConnection = false
    window.recentChatReplay = (lines) => lines.map(JSON.parse)
  })
  const result = Promise.withResolvers()
  const image = Promise.withResolvers()
  await page.route('**/replay/history-art.svg', async (route) => {
    await image.promise
    await route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="70" height="28"/>',
    })
  })
  let url
  await page.route(
    'https://recent-messages.robotty.de/api/v2/recent-messages/**',
    async (route) => {
      url = new URL(route.request().url())
      const updates = await result.promise
      await route.fulfill({
        headers: { 'Access-Control-Allow-Origin': '*' },
        json: { messages: updates.map((update) => JSON.stringify({ update, deleted: false })) },
      })
    },
  )
  try {
    await room(page, 'fern').click()
    await messages(page, 'fern', 1)
    assert.equal(url, undefined, 'joining with the default does not request history')
    await page.getByRole('button', { name: 'Open Account' }).click()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    const settings = page.getByRole('dialog', { name: 'Settings' })
    const optIn = settings.getByRole('checkbox', { name: 'Load recent chat history' })
    const link = settings.getByRole('link', { name: '(uses external API)' })
    assert.equal(await optIn.isChecked(), false)
    assert.equal(await link.getAttribute('href'), 'https://recent-messages.robotty.de/privacy')
    assert.equal(
      await link.evaluate((el) => getComputedStyle(el).color),
      await themeColor(page, '--color-accent'),
    )
    await link.click()
    assert.equal(await optIn.isChecked(), false)
    assert.deepEqual(await page.evaluate(() => window.chatReplay.openedLinks), [
      'https://recent-messages.robotty.de/privacy',
    ])
    await optIn.check()
    await settings.getByRole('button', { name: 'Save', exact: true }).click()
    await room(page, 'pond').click()
    const line = (id, timestamp, text) => ({
      kind: 'message',
      id,
      timestamp,
      text,
      senderId: 'fixture',
      senderName: 'Fern',
    })
    const live = line('live-joined', '2026-11-29T10:01:00Z', 'Right now')
    await page.evaluate((update) => window.chatReplay.publish('pond', update), live)
    const last = page.locator('[data-message-id="live-joined"]')
    await last.waitFor({ state: 'attached' })
    await layout(page)
    assert.equal(await last.isVisible(), false, 'live rows wait for recent history')
    result.resolve([
      {
        ...line('before-join', '2026-11-29T10:00:00Z', 'HistoryWave'),
        fragments: [{ kind: 'emote', text: 'HistoryWave', src: '/replay/history-art.svg' }],
      },
      line('another-old', '2026-11-29T10:00:01Z', 'A little earlier'),
      live,
    ])
    const first = page.locator('[data-message-id="before-join"]')
    await first.locator('img[alt="HistoryWave"]').waitFor({ state: 'attached' })
    await layout(page)
    assert.equal(await last.isVisible(), false, 'the batch stays hidden while an image is loading')
    image.resolve()
    await first.waitFor()
    await last.waitFor()
    assert.equal(url.pathname, '/api/v2/recent-messages/pond')
    assert.equal(url.searchParams.get('limit'), '100')
    assert.deepEqual(await timeline(page).locator('li p').allTextContents(), [
      '',
      'A little earlier',
      'Right now',
    ])
  } finally {
    result.resolve([])
    image.resolve()
  }
})

test('system notices start at the message column and have no timestamp', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  await messages(page, 'pond', 1)
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'notice',
      id: 'notice',
      text: 'Fern renewed their subscription for five months.',
      timestamp: new Date().toISOString(),
    }),
  )
  const notice = page.locator('[data-message-id="notice"]')
  await notice.waitFor()
  assert.equal(await notice.locator('time, .avatar').count(), 0)
  const body = page.locator('[data-message-id="pond-1"] p')
  assertPixels(
    (await notice.locator('.system-message span').boundingBox()).x,
    (await body.boundingBox()).x,
  )
})

test('a Twitch timeout names a clickable chatter even before they speak', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await page.route('https://bestlogs.lurkology.com/**', (route) =>
    route.fulfill({ json: { availableLogs: [] } }),
  )
  await room(page, 'pond').click()
  await page.evaluate(() => {
    const update = {
      kind: 'clear-sender',
      senderId: '20',
      timestamp: new Date().toISOString(),
    }
    window.chatReplay.publish('pond', {
      ...update,
      eventId: 'eventsub-timeout',
      notice: {
        text: 'timed has been timed out or banned.',
        exact: false,
        name: 'timed',
        login: 'timed',
      },
    })
    window.chatReplay.publish('pond', {
      ...update,
      eventId: 'irc-timeout',
      notice: {
        text: 'timed has been timed out for 10s.',
        exact: true,
        name: 'timed',
        login: 'timed',
      },
    })
  })

  const notice = timeline(page).locator('.system-message')
  const name = notice.getByRole('button', { name: 'View profile for timed' })
  await name.hover({ timeout: 2000 })
  assert.equal(await notice.textContent(), 'timed has been timed out for 10s.')
  assert.equal(
    await name.evaluate((button) => getComputedStyle(button).color),
    await notice.evaluate((line) => getComputedStyle(line).color),
  )
  assert.equal(
    await name.evaluate((button) => getComputedStyle(button).textDecorationLine),
    'underline',
  )
  await name.click()
  const profile = page.getByRole('dialog', { name: 'River' })
  await profile.getByText('Twitch ID 20').waitFor()
  await profile.getByRole('button', { name: 'Close River', exact: true }).click()
  await name.press('Enter')
  await profile.waitFor()
})

test('system notices link named participants in place, including a gift recipient and a raider', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await page.route('https://bestlogs.lurkology.com/**', (route) =>
    route.fulfill({ json: { availableLogs: [] } }),
  )
  await room(page, 'pond').click()
  await page.evaluate(() => {
    const river = { senderId: '20', senderName: 'River', senderLogin: 'river' }
    const recipient = { senderId: '21', senderName: 'Gift', senderLogin: 'gift' }
    const timestamp = new Date().toISOString()
    window.chatReplay.publish('pond', {
      kind: 'notice',
      id: 'gift',
      timestamp,
      text: 'River sent a gift sub to Gift!',
      noticeChatters: [river, recipient],
    })
    window.chatReplay.publish('pond', {
      kind: 'notice',
      id: 'raid',
      timestamp,
      text: '40 raiders from River joined!',
      noticeChatters: [river],
    })
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'streak',
      timestamp,
      ...river,
      notice: 'River watched 20 streams!',
      text: 'I was here',
    })
    window.chatReplay.publish('pond', {
      kind: 'notice',
      id: 'plain-notice',
      timestamp,
      text: 'The room was cleared.',
    })
  })

  const system = (id) => timeline(page).locator(`[data-message-id="${id}"] .system-message`)
  const recipient = system('gift').getByRole('button', {
    name: 'View profile for Gift',
    exact: true,
  })
  await recipient.waitFor({ timeout: 2000 })
  assert.equal(await system('gift').textContent(), 'River sent a gift sub to Gift!')
  assert.deepEqual(await system('gift').getByRole('button').allTextContents(), ['River', 'Gift'])
  assert.equal(
    await system('raid').getByRole('button', { name: 'View profile for River' }).count(),
    1,
  )
  assert.equal(await system('raid').textContent(), '40 raiders from River joined!')
  await system('streak').getByRole('button', { name: 'View profile for River' }).waitFor()
  assert.equal(await system('plain-notice').getByRole('button').count(), 0)
  await recipient.click()
  await page.getByRole('dialog').getByText('Twitch ID 21').waitFor()
})

test('Kick reveals live and recent messages together when its first history batch ends', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 }, () => {
    window.kickPublisherReplay = true
    window.waitForKickHistory = true
    window.extraJoinedChannels = [['107', 'sunset', 'kick']]
  })
  await page.getByRole('button', { name: 'Open sunset Kick chat' }).click()
  await page.evaluate(() => {
    window.chatReplay.messages('sunset', 1, 1)
    window.chatReplay.publish('sunset', {
      kind: 'message',
      historical: true,
      id: 'old-kick',
      senderId: 'fixture',
      senderName: 'Fern',
      timestamp: '2026-01-01T11:59:00Z',
      text: 'Before joining',
    })
  })
  const live = page.locator('[data-message-id="sunset-1"]')
  const old = page.locator('[data-message-id="old-kick"]')
  await old.waitFor({ state: 'attached' })
  assert.equal(await live.isVisible(), false)
  assert.equal(await old.isVisible(), false)
  await page.evaluate(() => window.chatReplay.publish('sunset', { kind: 'history-ready' }))
  await live.waitFor()
  assert.deepEqual(
    await timeline(page)
      .locator('li')
      .evaluateAll((rows) => rows.map((row) => row.dataset.messageId)),
    ['old-kick', 'sunset-1'],
  )
})

test('the first sent message holds its geometry when the Twitch echo supplies its badges', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 }, () =>
    localStorage.setItem(
      'chatAppearance',
      JSON.stringify({ layout: 'stacked', showAvatars: false }),
    ),
  )
  await room(page, 'pond').click()

  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('hello')
  await draft.press('Enter')
  // Twitch acknowledges the send separately from delivery of its decorated chat message.
  const row = page.locator('[data-message-id="sent-1"]')
  await row.waitFor({ state: 'attached' })
  await layout(page)
  assert.equal(await row.isVisible(), false, 'the unadorned receipt must not flash')
  await page.evaluate(() =>
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'sent-1',
      senderId: '1',
      senderName: 'viewer',
      text: 'hello',
      badges: ['moderator/1'],
      timestamp: new Date().toISOString(),
    }),
  )
  await row.locator('.chat-badge').waitFor()
  assert.equal(await row.locator('strong').innerText(), 'viewer')
})

test('a reader can finish a visible message after the live history rolls over', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 })
  await room(page, 'pond').click()
  await messages(page, 'pond', 0, 300)
  await placeRow(page, 'pond-2', -5)
  const visible = page.locator('[data-message-id="pond-3"]')
  const before = await visible.boundingBox()
  await messages(page, 'pond', 300, 320)
  assert.deepEqual(await visible.count(), 1, 'the row under the reader survives eviction')
  assert.deepEqual(await visible.boundingBox(), before)
  await page.getByRole('button', { name: 'Jump to latest' }).click()
  await assertBottom(page)
  assert.equal(await visible.count(), 0)
  assert.equal(await timeline(page).locator('li').count(), 300)
})

test('a slow sender photo waits offscreen while a ready message appears', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.avatarReplay = {
      read: (ids) => ({
        avatars: Object.fromEntries(ids.map((id) => [id, '/replay/slow-photo.svg'])),
      }),
    }
  })
  const requested = page.waitForRequest('**/replay/slow-photo.svg')
  const response = Promise.withResolvers()
  await page.route('**/replay/slow-photo.svg', async (route) => {
    await response.promise
    await route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    })
  })
  await room(page, 'pond').click()
  await page.evaluate(() => {
    for (const [id, senderId] of [
      ['slow-photo', '19'],
      ['ready', ''],
    ]) {
      window.chatReplay.publish('pond', {
        kind: 'message',
        id,
        senderId,
        senderName: 'River',
        text: id,
        timestamp: new Date().toISOString(),
      })
    }
  })
  let readyPosition
  const ready = page.locator('[data-message-id="ready"]')
  try {
    await requested
    assert.equal(await page.locator('[data-message-id="slow-photo"]').isVisible(), false)
    assert.equal(await page.locator('[data-message-id="ready"]').isVisible(), true)
    readyPosition = await ready.boundingBox()
  } finally {
    response.resolve()
  }
  const photo = page.locator('[data-message-id="slow-photo"] .profile-image')
  await photo.waitFor()
  assert.ok(await photo.evaluate((img) => img.complete && img.naturalWidth > 0))
  assert.deepEqual(
    await ready.boundingBox(),
    readyPosition,
    'a late avatar cannot push a visible message down',
  )
})

test('open a channel from the sidebar search without the popup resizing', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 }, () => {
    window.extraJoinedChannels = Array.from({ length: 16 }, (_, index) => [
      String(200 + index),
      'overflow' + index,
    ])
  })
  const opener = page.getByRole('button', { name: 'Search chats' })
  const dialog = page.getByRole('dialog', { name: 'Search chats' })
  const search = page.getByRole('textbox', { name: 'Search Twitch channels' })
  const results = page.getByRole('list', { name: 'Matching Twitch channels' })
  const focused = results.locator('button:focus')

  const home = page.locator('main')
  const panel = await home.boundingBox()
  const welcome = await home.locator('header').boundingBox()
  assert.equal(await home.getByRole('heading').textContent(), 'hi')
  assertPixels(welcome.x + welcome.width / 2, panel.x + panel.width / 2)
  assertPixels(welcome.y + welcome.height / 2, panel.y + panel.height / 2)
  assert.equal(await home.locator('input').count(), 0)
  assert.equal(await opener.getAttribute('draggable'), 'false')
  const chatList = page.locator('nav .channels')
  assert.equal(
    await chatList.locator(':scope > :last-child').getAttribute('aria-label'),
    'Search chats',
  )
  const searchRowInView = () =>
    opener.evaluate((button) => {
      const row = button.getBoundingClientRect()
      const list = button.parentElement.getBoundingClientRect()
      return row.top < list.bottom && row.bottom > list.top
    })
  assert.equal(await searchRowInView(), false)
  await chatList.evaluate((list) => (list.scrollTop = list.scrollHeight))
  assert.equal(await searchRowInView(), true)

  await opener.press('Enter')
  await dialog.waitFor()
  assert.ok(await search.evaluate((input) => input === document.activeElement))
  const popupBounds = await dialog.boundingBox()
  const fieldBounds = await search.boundingBox()
  await search.fill('overflow')
  await results.getByRole('button').last().waitFor()
  const scrollport = results.locator('..')
  assert.ok(await scrollport.evaluate((list) => list.scrollHeight > list.clientHeight))
  assert.deepEqual(await dialog.boundingBox(), popupBounds)
  assert.deepEqual(await search.boundingBox(), fieldBounds)
  await search.press('ArrowUp')
  assert.match(await focused.innerText(), /overflow15/)
  await focused.press('Escape')
  await search.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  assert.ok(await opener.evaluate((button) => button === document.activeElement))
  await opener.click()

  await search.fill('river')
  await search.press('ArrowDown')
  assert.match(await focused.innerText(), /pond on the river/)
  await page.keyboard.press('ArrowDown')
  await results.getByRole('button', { name: /reed on the river/ }).waitFor()
  assert.match(await focused.innerText(), /fern on the river/)
  await page.keyboard.press('Escape')
  assert.ok(await search.evaluate((input) => input === document.activeElement))
  assert.equal(await search.inputValue(), 'river')
  await search.press('ArrowUp')
  await page.keyboard.press('ArrowUp')
  assert.match(await focused.innerText(), /reed on the river/)
  await page.keyboard.press('Enter')
  await page.locator('nav [aria-current="page"][aria-label="Open reed chat"]').waitFor()

  await page.getByRole('button', { name: 'Open Home' }).click()
  await page.evaluate(() => window.chatReplay.signOut())
  await opener.click()
  const guest = page.getByRole('textbox', { name: 'Twitch channel login' })
  await guest.fill('ree')
  await guest.press('ArrowDown')
  await page.keyboard.press('Enter')
  await page.locator('nav [aria-current="page"][aria-label="Open reed chat"]').waitFor()
})

test('sidebar avatars stay aligned with Home when the list starts scrolling', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.extraJoinedChannels = Array.from({ length: 10 }, (_, i) => [
      String(100 + i),
      'river' + i,
    ])
  })
  const sidebar = page.locator('nav .channels')
  const avatar = room(page, 'pond').locator('.avatar')
  const center = (locator) =>
    locator.evaluate((el) => {
      const box = el.getBoundingClientRect()
      return box.x + box.width / 2
    })
  const homeCenter = await center(page.locator('nav .round-action').first())
  assert.equal(await sidebar.evaluate((el) => el.scrollHeight > el.clientHeight), false)
  assert.equal(await center(avatar), homeCenter)
  await page.setViewportSize({ width: 500, height: 420 })
  await layout(page)
  assert.ok(await sidebar.evaluate((el) => el.scrollHeight > el.clientHeight))
  assert.equal(await center(avatar), homeCenter)
  const rightEdge = await sidebar.evaluate((el) => el.getBoundingClientRect().left + el.clientWidth)
  const count = await room(page, 'pond').locator('.count').boundingBox()
  assert.ok(count.x + count.width <= rightEdge, 'the viewer count fits beside the scrollbar')
  await room(page, 'river9').scrollIntoViewIfNeeded()
  assert.ok(await sidebar.evaluate((el) => el.scrollTop > 0))
  assert.equal(await center(room(page, 'river9').locator('.avatar')), homeCenter)
})

test('live channels lead the sidebar while both groups follow the saved drag order', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 800 }, () => {
    window.extraJoinedChannels = [
      ['80', 'reed'],
      ['93', 'drift'],
    ]
  })
  await page.clock.install()
  await page.reload()
  const assertOrder = async (...logins) => {
    const buttons = page.locator('nav .channels .rail-slot button')
    assert.deepEqual(
      await buttons.evaluateAll((items) => items.map((item) => item.ariaLabel)),
      logins.map((login) => `Open ${login} chat`),
    )
  }
  const before = (from, to) =>
    room(page, from).dragTo(room(page, to), { targetPosition: { x: 20, y: 3 } })
  await room(page, 'reed').getByText('LIVE').waitFor()
  await assertOrder('pond', 'reed', 'fern', 'drift')
  await before('fern', 'pond')
  await assertOrder('pond', 'reed', 'fern', 'drift')
  await before('reed', 'pond')
  await before('drift', 'fern')
  await assertOrder('reed', 'pond', 'drift', 'fern')
  await room(page, 'fern').click()
  await page.evaluate(() => {
    window.chatReplay.streams.push({ id: '72', streamId: 'fern-one' })
    window.chatReplay.publish('fern', { kind: 'stream-online', streamId: 'fern-one' })
  })
  await room(page, 'fern').getByText('LIVE').waitFor()
  await assertOrder('reed', 'pond', 'fern', 'drift')
  await page.evaluate(() => {
    window.chatReplay.streams = window.chatReplay.streams.filter((entry) => entry.id !== '51')
  })
  await page.clock.fastForward(61_000)
  await room(page, 'pond').getByText('LIVE').waitFor({ state: 'detached' })
  await assertOrder('reed', 'fern', 'pond', 'drift')
  assert.equal(await room(page, 'fern').getAttribute('aria-current'), 'page')
  await page.evaluate(() => window.chatReplay.signOut())
  await room(page, 'reed').getByText('LIVE').waitFor({ state: 'detached' })
  await assertOrder('reed', 'pond', 'drift', 'fern')
})

test('reorder joined channels and send a clickable link with Enter', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 })
  const fern = room(page, 'fern')
  const pond = room(page, 'pond')
  await fern.click()
  await page.evaluate(() => {
    window.chatReplay.streams.push({ id: '72', streamId: 'fern-one' })
    window.chatReplay.publish('fern', { kind: 'stream-online', streamId: 'fern-one' })
  })
  await fern.getByText('LIVE').waitFor()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const text = 'Watch (https://example.org/watch?v=1) and twitch.tv/ol_web.'
  await draft.fill(text)
  await fern.dragTo(pond, { targetPosition: { x: 20, y: 3 } })
  const first = page.locator('nav [aria-label$=" chat"]').first()
  assert.equal(await first.getAttribute('aria-label'), 'Open fern chat')
  assert.equal(await first.getAttribute('aria-current'), 'page')
  assert.equal(await draft.innerText(), text)
  await draft.press('Enter')
  const line = page.locator('[data-message-id="sent-1"]')
  await line.waitFor()
  assert.equal(await line.locator('p').innerText(), text)
  await line.getByRole('link', { name: 'twitch.tv/ol_web' }).click()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.openedLinks), [
    'https://twitch.tv/ol_web',
  ])
  assert.equal(await draft.innerText(), '')
  assert.equal(await page.locator('main > header').count(), 0)
  for (const [element, enabled] of [
    [draft, true],
    [line.locator('p'), true],
    [page.locator('.window-brand'), false],
  ]) {
    assert.equal(
      await element.evaluate((el) =>
        el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })),
      ),
      enabled,
    )
    assert.equal(
      await element.evaluate((el) => getComputedStyle(el).userSelect),
      enabled ? 'text' : 'none',
    )
  }
  assert.equal(
    await line.locator('p').evaluate((el) => getComputedStyle(el, '::selection').backgroundColor),
    await page
      .locator('.round-action')
      .first()
      .evaluate((el) => getComputedStyle(el).backgroundColor),
  )
  const fade = () => page.locator('main').evaluate((el) => getComputedStyle(el).animationDuration)
  assert.equal(await fade(), '0s')
  await page.getByRole('button', { name: 'Open Home' }).click()
  assert.equal(await fade(), '0.2s')
  await page.emulateMedia({ reducedMotion: 'reduce' })
  assert.equal(await fade(), '0s')
})

for (const [layout, percent] of [
  ['stacked', 100],
  ['inline', 150],
]) {
  test(`wrapped chat links stay clickable between lines in ${layout} chat`, async (t) => {
    const page = await openDesktop(t, { width: 360, height: 600 })
    await page.evaluate(
      ({ layout, percent }) =>
        localStorage.setItem(
          'chatAppearance',
          JSON.stringify({ layout, fontSizePercent: percent }),
        ),
      { layout, percent },
    )
    await page.reload()
    await room(page, 'fern').click()
    const url = 'https://example.org/' + 'abcdefgh'.repeat(12)
    await page.evaluate(
      (url) =>
        window.chatReplay.publish('fern', {
          kind: 'message',
          id: 'wrapped',
          senderName: 'Fern',
          senderId: '8',
          text: 'Read ' + url + ' here.',
          timestamp: new Date().toISOString(),
        }),
      url,
    )
    const link = page.getByRole('link', { name: url })
    await link.scrollIntoViewIfNeeded()
    const { points, plainText } = await link.evaluate((a) => {
      const range = document.createRange()
      range.selectNodeContents(a)
      const lines = [...range.getClientRects()]
      const points = lines.slice(1).map((line, i) => {
        const previous = lines[i]
        const x = (Math.max(previous.left, line.left) + Math.min(previous.right, line.right)) / 2
        for (let y = Math.ceil(previous.bottom); y < line.top; y++) {
          if (document.elementFromPoint(x, y)?.closest('a') !== a) {
            throw new Error(`The URL misses a pixel between lines ${i + 1} and ${i + 2}`)
          }
        }
        return { x, y: (previous.bottom + line.top) / 2 }
      })
      const suffixText = [...a.parentNode.childNodes].find((node) =>
        node.textContent.includes('here.'),
      )
      range.selectNodeContents(suffixText)
      const suffix = range.getClientRects()[0]
      return {
        points,
        plainText: { x: suffix.x + suffix.width / 2, y: suffix.y + suffix.height / 2 },
      }
    })
    assert.ok(points.length >= 2, 'the URL wraps across at least three lines')
    await page.mouse.click(plainText.x, plainText.y)
    assert.deepEqual(await page.evaluate(() => window.chatReplay.openedLinks), [])
    for (const { x, y } of points) await page.mouse.click(x, y)
    assert.deepEqual(
      await page.evaluate(() => window.chatReplay.openedLinks),
      points.map(() => url),
    )
  })
}

test('start and reply to private whispers and isolate accounts', async (t) => {
  await verifyWhispers(await openDesktop(t, { width: 360, height: 420 }))
})

test('leave a whisper from the sidebar with the pointer or keyboard', async (t) => {
  await verifyLeaveWhisper(await openDesktop(t, { width: 360, height: 420 }))
})

test('complete viewer commands and keep them out of public chat', async (t) => {
  await verifyChatCommands(await openDesktop(t, { width: 360, height: 420 }))
})

test('public reading continues through a ban in the compact chat', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 })
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('saved draft')
  await page.evaluate(() => {
    window.chatReplay.publish('pond', { kind: 'banned' })
    window.chatReplay.publish('pond', { kind: 'read-only', reason: 'banned' })
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'public-after-ban',
      senderId: '8',
      senderName: 'Creek',
      text: 'Public reading continues',
      timestamp: '2026-12-11T12:00:00Z',
    })
  })
  await settleChat(page)
  await page.locator('[data-message-id="public-after-ban"]').waitFor()
  assert.equal(await draft.innerText(), 'saved draft')
  assert.equal(await draft.isEditable(), false)
  assert.equal(
    await page.getByRole('button', { name: 'Send message', exact: true }).isEnabled(),
    false,
  )
  const toast = page.getByRole('complementary', { name: 'Chat notification' })
  assert.match(await toast.innerText(), /You can still read chat/)
  await toast.getByRole('button', { name: 'Retry sending', exact: true }).click()
  await toast.waitFor({ state: 'hidden' })
  assert.equal(await draft.isEditable(), true)
  assert.equal(await draft.innerText(), 'saved draft')
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [])
  await page.evaluate(() =>
    window.chatReplay.publish('pond', { kind: 'read-only', reason: 'banned' }),
  )
  await toast.waitFor()
  await toast.getByRole('button', { name: 'Dismiss notification' }).click()
  await toast.waitFor({ state: 'hidden' })
  assert.equal(await draft.isEditable(), false)
  await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'public-after-ban'))
  await page.locator('[data-message-id="public-after-ban"].deleted').waitFor()
  assert.deepEqual(await page.evaluate(() => window.chatReplay.sends), [])
})

for (const viewport of [
  { width: 500, height: 1000 },
  { width: 360, height: 420 },
]) {
  test(`action colors and chat toasts at ${viewport.width} x ${viewport.height}`, async (t) => {
    await verifyActionColorsAndToasts(await openDesktop(t, viewport), viewport.width)
  })
}

test('personal 7TV emotes follow the viewer across two composers', async (t) => {
  await verifyPersonalSevenTv(
    await openDesktop(t, { width: 500, height: 1000 }, personalSetFixture),
  )
})

test('personal 7TV artwork follows only the announced sender in joined chats', async (t) => {
  await verifySenderEmotes(await openDesktop(t, { width: 500, height: 1000 }, presenceFixture))
})

for (const viewport of [
  { width: 500, height: 1000 },
  { width: 360, height: 420 },
]) {
  test(`read Twitch GIFs, hold the reading position and copy their caption at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatGifs(await openDesktop(t, viewport))
  })

  test(`change chat appearance across rooms at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatAppearance(await openDesktop(t, viewport))
  })

  test(`browse a large emote picker at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyLargePicker(await openPickerDesktop(t, viewport, largeCatalogue))
  })
}

// Interaction workflows run once in the tighter viewport. Repeat viewports only
// for tests that exercise wrapping, overflow, responsive layout or scroll bounds.
for (const platform of ['Twitch', 'Kick']) {
  test(`pick Unicode emoji and flags, undo and send on ${platform}`, async (t) => {
    const page = await openPickerDesktop(t, { width: 360, height: 420 }, () => {
      window.kickPublisherReplay = true
      window.extraJoinedChannels = [['107', 'sunset', 'kick']]
    })
    await verifyUnicodeEmoji(page, platform)
  })
}

describe('compact chat interactions', () => {
  const viewport = { width: 360, height: 420 }

  test(`hold Send and Ctrl+Enter at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyHoldToSend(await openDesktop(t, viewport))
  })
  test(`filter both rooms at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatFilters(await openDesktop(t, viewport))
  })
  test(`read workspace statistics at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatStatistics(await openDesktop(t, viewport))
  })
  test(`switch saved Twitch viewers at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifySavedAccounts(await openDesktop(t, viewport))
  })
  test(`toggle local slow mode in one channel at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyLocalSlowMode(await openDesktop(t, viewport))
  })
  test(`hear and mute mentions across rooms at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyMentionSounds(await openDesktop(t, viewport))
  })
  test(`mute go-live notifications by channel at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyGoLiveNotifications(await openDesktop(t, viewport))
  })
  test(`read Twitch badges at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatBadges(await openDesktop(t, viewport, badgeFixture))
  })
  test(`show Twitch profile photos at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyProfileAvatars(await openDesktop(t, viewport, avatarFixture))
  })
  test(`reply to a message in its room at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatReplies(await openDesktop(t, viewport))
  })
  test(`mention a recent chatter at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyChatMentions(await openDesktop(t, viewport))
  })
  test(`use Notepad commands across rooms at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyNotepad(await openDesktop(t, viewport))
  })
  test(`pick an emote into the selection at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyPickerEditing(await openPickerDesktop(t, viewport))
  })
  test(`IME composition finishes before emote completion at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport)
    await verifyEmoteComposition(page)
  })
  test(`undo a cycled completion and delete whole emotes at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport)
    await verifyEmoteUndo(page)
  })
  test(`cycle emotes at the caret at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport)
    await verifyEmoteCycling(page)
  })
  test(`copy to draft and paste over an emote at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport)
    await verifyEmoteClipboard(page)
  })
})

test('Twitch emote suggestions follow the active viewer and broadcaster', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, viewerEmoteFixture)
  await verifyViewerEmotes(page)
})

test('the emote picker follows the active Twitch viewer', async (t) => {
  await verifyTwitchPicker(await openPickerDesktop(t, { width: 500, height: 1000 }, rankingFixture))
})

test('BetterTTV picking and Tab completion use the active room from guest reading through sending', async (t) => {
  await verifyBetterTtv(await openPickerDesktop(t, { width: 500, height: 1000 }, betterTtvFixture))
})

test('FrankerFaceZ uses enabled names and room artwork in the picker and completion', async (t) => {
  await verifyFfz(await openPickerDesktop(t, { width: 500, height: 1000 }, ffzFixture))
})

test('a returning Twitch emote preserves the selection while the picker is open', async (t) => {
  await verifySelectionDuringLookup(
    await openPickerDesktop(t, { width: 500, height: 1000 }, viewerEmoteFixture),
  )
})

test('emote ranking follows confirmed sends across rooms, accounts and restart', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, rankingFixture)
  await verifyEmoteRanking(page)
})

test('sending before emotes load and confirming after an account switch', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, rankingFixture)
  await verifyPendingEmoteSend(page)
})

test('rejoining a channel ignores its old Twitch emote lookup', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.viewerEmoteLookup = async () => {
      const old = !window.releaseEmotes
      if (old)
        await new Promise((resolve) => {
          window.releaseEmotes = resolve
        })

      return [{ kind: 'emote', text: old ? 'OldWave' : 'NewWave', src: '/replay/wave.gif' }]
    }
  })
  await page.evaluate(() =>
    window.chatReplay.signIn({ id: '1', login: 'viewer', canReadEmotes: true }),
  )
  await room(page, 'pond').click()
  await page.waitForFunction(() => !!window.releaseEmotes)
  await room(page, 'pond').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Leave chat' }).click()
  await room(page, 'pond').waitFor({ state: 'detached' })
  await openResult(page, 'pond')
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('NewW')
  await draft.press('Tab')
  assert.equal(
    await draft.locator('[data-draft-emote]').getAttribute('data-draft-emote'),
    'NewWave',
  )
  await page.evaluate(() => window.releaseEmotes())
  await draft.fill('OldW')
  await draft.press('Tab')
  assert.equal(await draft.locator('[data-draft-emote]').count(), 0)
  await page.getByRole('button', { name: 'Open Home' }).click()
  await room(page, 'pond').click()
  assert.equal(await page.evaluate(() => window.chatReplay.viewerEmoteReads.length), 2)
})

test('typing after a completed emote separates the copied and submitted words', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 })
  await page.route('**/replay/Kappa.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg"/>',
    }),
  )
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  await draft.fill('Kapp')
  await draft.press('Tab')
  await draft.getByRole('img', { name: 'Kappa', exact: true }).waitFor()
  await page.keyboard.type('xd')
  const send = page.getByRole('button', { name: 'Send message' })
  assert.equal(await copyDraft(draft), 'Kappa xd')
  await send.click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), 'Kappa xd')

  await draft.fill('Kapp')
  await draft.press('Tab')
  await page.keyboard.type('Kapp')
  await draft.press('Tab')
  assert.equal(await draft.getByRole('img', { name: 'Kappa', exact: true }).count(), 2)
  assert.equal(await copyDraft(draft), 'Kappa Kappa')
  await send.click()
  await page.evaluate(() => {
    const text = window.chatReplay.sends.at(-1).text
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'sent-2',
      senderId: '1',
      senderName: 'Viewer',
      timestamp: new Date().toISOString(),
      text,
      fragments: [{ kind: 'text', text }],
    })
  })
  const sent = page.locator('[data-message-id="sent-2"] p')
  await sent.getByRole('img', { name: 'Kappa' }).first().waitFor()
  assert.equal(await sent.getByRole('img', { name: 'Kappa' }).count(), 2)
  assert.equal(await sent.textContent(), ' ')
})

test('removing the spaces around a completed emote shows the literal draft text', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 })
  await page.route('**/replay/Kappa.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg"/>',
    }),
  )
  await room(page, 'pond').click()
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const emote = draft.getByRole('img', { name: 'Kappa', exact: true })
  await draft.pressSequentially('z Kapp')
  await draft.press('Tab')
  await emote.waitFor()
  await draft.pressSequentially('z')

  await draft.press('ArrowLeft')
  await draft.press('Backspace')
  assert.equal(await draft.innerText(), 'z Kappaz')
  await draft.press('Control+z')
  assert.ok(await emote.isVisible(), 'undo restores the separating space and emote')

  await draft.press('Home')
  await draft.press('ArrowRight')
  await draft.press('Delete')
  assert.equal(await draft.innerText(), 'zKappa z')

  await draft.press('End')
  await draft.press('ArrowLeft')
  await draft.press('Backspace')
  assert.equal(await draft.innerText(), 'zKappaz')
  await room(page, 'fern').click()
  await room(page, 'pond').click()

  assert.equal(await draft.innerText(), 'zKappaz')
  assert.equal(await copyDraft(draft), 'zKappaz')
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), 'zKappaz')
})

test('the draft count appears for text and leaves the draft and icons in place', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 }, () => {
    window.kickChatReplay = true
    window.extraJoinedChannels = [['107', 'sunset', 'kick']]
  })
  const draftArea = page.getByRole('region', { name: 'Message composer' }).locator('.compose-draft')
  const draft = page.getByRole('textbox', { name: 'Message draft' })
  const counter = page.locator('[data-tooltip="Draft character count"]')
  const smile = page.getByRole('button', { name: 'Open emotes' })
  const icon = smile.locator('.ui-icon')
  const notepad = page.getByRole('button', { name: 'Open notepad' }).locator('.ui-icon')

  for (const name of ['Open pond chat', 'Open sunset Kick chat']) {
    await page.getByRole('button', { name, exact: true }).click()
    const [buttonBox, iconBox] = [await smile.boundingBox(), await icon.boundingBox()]
    const notepadBox = await notepad.boundingBox()
    assertPixels(iconBox.x + iconBox.width / 2, buttonBox.x + buttonBox.width / 2)
    assertPixels(iconBox.y + iconBox.height / 2, buttonBox.y + buttonBox.height / 2)
    assertPixels(iconBox.y + iconBox.height / 2, notepadBox.y + notepadBox.height / 2)

    const area = await draftArea.boundingBox()
    for (const size of [0, 1, 10, 100, 1001, 0, 501]) {
      await draft.fill('🐸'.repeat(size))
      const field = await draft.boundingBox()
      const [topPadding, leftPadding] = await draft.evaluate((el) => {
        const style = getComputedStyle(el)
        return [parseFloat(style.paddingTop), parseFloat(style.paddingLeft)]
      })
      assertPixels(field.y - area.y + topPadding, field.x - area.x + leftPadding)
      assert.deepEqual([await smile.boundingBox(), await icon.boundingBox()], [buttonBox, iconBox])

      if (size) {
        assert.equal(await counter.textContent(), String(size))
        const box = await counter.boundingBox()
        const topInset = box.y - area.y
        const leftInset = box.x - area.x
        assert.ok(topInset >= 0 && topInset <= 4, 'the count hugs the top edge of the draft')
        assert.ok(leftInset >= 0 && leftInset <= 4, 'the count hugs the left edge of the draft')
      } else {
        assert.ok(await counter.isHidden())
      }
    }
  }
  await room(page, 'pond').click()
  await page.getByRole('button', { name: 'Send message' }).click()
  assert.equal(await page.evaluate(() => window.chatReplay.sends.at(-1).text), '🐸'.repeat(501))
})

test('pasted line breaks keep their exact character count and outgoing text', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 })
  await verifyPastedWhitespace(page)
})

test('typing through an emote, committing with Space and counting its raw name', async (t) => {
  const page = await openDesktop(t, { width: 360, height: 420 })
  await verifyTypedNames(page)
})

test('the composer completes a local 7TV emote in each room and sends its exact name', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 })
  await verifyComposerCompletion(page)
})

test('Tab completes punctuation and Unicode emotes in Twitch and Kick drafts', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, () => {
    window.kickChatReplay = true
    window.extraJoinedChannels = [['107', 'sunset', 'kick']]
    const artwork = {
      '????': { id: 'questions', src: '/replay/punctuation.svg', width: 32, height: 32 },
      'Wow!?': { id: 'wow', src: '/replay/punctuation.svg', width: 32, height: 32 },
      '🐸!': { id: 'frog', src: '/replay/punctuation.svg', width: 32, height: 32 },
      ΛΟΣΑ: { id: 'greek-alias', src: '/replay/punctuation.svg', width: 32, height: 32 },
    }
    window.rankingReplay = { rooms: { 51: artwork, 107: artwork }, read: () => ({}) }
    window.viewerEmoteLookup = () => [
      { kind: 'emote', text: '<3', src: '/replay/punctuation.svg', width: 32, height: 32 },
    ]
  })
  await page.route('**/replay/punctuation.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>',
    }),
  )
  const draft = page.getByRole('textbox', { name: 'Message draft' })

  for (const name of ['Open pond chat', 'Open sunset Kick chat']) {
    await page.getByRole('button', { name, exact: true }).click()
    await page.getByRole('button', { name: 'Open emotes' }).click()
    const picker = page.getByRole('dialog', { name: 'Emotes' })
    await picker.getByRole('button', { name: '????', exact: true }).waitFor()
    await page.keyboard.press('Escape')
    await picker.waitFor({ state: 'hidden' })

    for (const [prefix, emote] of [
      ['??', '????'],
      ['🐸', '🐸!'],
      ['ΛΟΣ', 'ΛΟΣΑ'],
      ['λος', 'ΛΟΣΑ'],
    ]) {
      await draft.fill(prefix)
      await draft.press('Tab')
      assert.equal(await draft.getByRole('img', { name: emote, exact: true }).count(), 1, prefix)
    }

    await draft.fill('hello wow! everyone')
    await draft.press('End')
    for (let i = 0; i < ' everyone'.length; i++) await draft.press('ArrowLeft')
    await draft.press('Tab')
    assert.equal(await draft.getByRole('img', { name: 'Wow!?', exact: true }).count(), 1)
    assert.equal(await copyDraft(draft), 'hello Wow!? everyone')

    await draft.fill('what??')
    await draft.press('Tab')
    assert.equal(await draft.innerText(), 'what??')
    assert.ok(await draft.evaluate((field) => document.activeElement === field))
  }

  await room(page, 'pond').click()
  await page.evaluate(() =>
    window.chatReplay.signIn({ id: '1', login: 'viewer', canReadEmotes: true }),
  )
  await page.getByRole('button', { name: 'Open emotes' }).click()
  const picker = page.getByRole('dialog', { name: 'Emotes' })
  await picker.getByRole('button', { name: '<3', exact: true }).waitFor()
  await page.keyboard.press('Escape')
  await picker.waitFor({ state: 'hidden' })
  await draft.fill('<')
  await draft.press('Tab')
  assert.equal(await draft.getByRole('img', { name: '<3', exact: true }).count(), 1)
  assert.equal(await copyDraft(draft), '<3')
})

test('a wide emote keeps its aspect ratio and text-bottom alignment in live chat', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 })
  await page.route('**/wide-emote.svg', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="70" height="28"><rect width="70" height="28"/></svg>',
    }),
  )
  await room(page, 'pond').click()
  await page.evaluate(() => {
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'wide',
      senderId: 'river',
      senderName: 'River',
      timestamp: '2026-11-28T18:30:00Z',
      text: 'hey  Wide!',
      fragments: [
        { kind: 'text', text: 'hey  ' },
        { kind: 'emote', text: 'Wide', src: '/wide-emote.svg' },
        { kind: 'text', text: '!' },
      ],
    })
  })

  const image = timeline(page).getByRole('img', { name: 'Wide' })
  const box = await image.evaluate(async (image) => {
    await image.decode()
    const { width, height } = image.getBoundingClientRect()

    return { width, height, align: getComputedStyle(image).verticalAlign }
  })
  assertPixels(box.width, 84)
  assertPixels(box.height, 33.6)
  assert.equal(box.align, 'text-bottom')
})

test('7TV reserves the advertised width while its artwork is loading', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 })
  const download = Promise.withResolvers()
  await page.route('https://cdn.7tv.app/emote/wide/*', async (route) => {
    await download.promise
    await route.abort()
  })
  await room(page, 'pond').click()
  await page.evaluate(() => {
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'reserved',
      senderId: 'river',
      senderName: 'River',
      timestamp: '2026-11-28T18:30:00Z',
      text: 'hey  Wide',
      fragments: [{ kind: 'text', text: 'hey  Wide' }],
    })
  })

  const image = timeline(page).getByRole('img', { name: 'Wide' })
  try {
    await image.waitFor({ state: 'attached' })
    const box = await image.boundingBox()
    assertPixels(box.width, 84)
    assertPixels(box.height, 33.6)
  } finally {
    download.resolve()
  }
  await image.waitFor({ state: 'detached' })
  assert.equal(await timeline(page).locator('li p').textContent(), 'hey  Wide')
})

function delayPondCatalogue() {
  const lookup = Promise.withResolvers()
  window.firstPondLookup = lookup.promise
  window.finishPondLookup = lookup.resolve
}

test('the first 7TV lookup preserves the visible row and pixel offset', async (t) => {
  const page = await openDesktop(t, { width: 500, height: 1000 }, delayPondCatalogue)
  await page.route('https://cdn.7tv.app/emote/wide/*', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="70" height="28"/>',
    }),
  )
  await room(page, 'pond').click()
  await page.evaluate(() => {
    for (let i = 0; i < 100; i++) {
      window.chatReplay.publish('pond', {
        kind: 'message',
        id: 'row-' + i,
        senderId: 'river',
        senderName: 'River',
        timestamp: '2026-11-29T10:00:00Z',
        text: 'Wide Wide Wide',
        fragments: [{ kind: 'text', text: 'Wide Wide Wide' }],
      })
    }
  })
  await layout(page)
  await placeRow(page, 'row-50', -6)
  const row = timeline(page).locator('[data-message-id="row-50"]')
  assert.equal(await row.locator('img').count(), 0)
  await page.evaluate(() => window.finishPondLookup())
  await row.locator('img').first().waitFor({ state: 'attached' })
  await layout(page)
  await assertPlace(page, 'row-50', -6)
  await assertUnread(page, 'pond', false)
})

for (const viewport of [
  { width: 500, height: 1000 },
  { width: 360, height: 420 },
]) {
  test(`busy emote chat at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport, delayPondCatalogue)
    await verifyBusyEmoteChat(page)
  })

  test(`an animated overlay stack at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyEmoteStacks(await openDesktop(t, viewport))
  })

  test(`two joined chats at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport)

    const draft = page.getByRole('textbox', { name: 'Message draft' })
    const search = page.getByRole('button', { name: 'Search chats' })
    const home = page.getByRole('button', { name: 'Open Home' })
    const jump = page.getByRole('button', { name: 'Jump to latest' })
    const leave = page.getByRole('menuitem', { name: 'Leave chat' })

    await messages(page, 'pond', 0, 300)
    await messages(page, 'fern', 0, 60)
    await assertUnread(page, 'pond', true)
    await assertUnread(page, 'fern', true)
    await room(page, 'pond').click()
    await assertUnread(page, 'pond', false)
    assert.equal(await room(page, 'pond').getAttribute('aria-current'), 'page')
    await assertBottom(page)
    await draft.fill('Pond draft')
    await placeRow(page, 'pond-130', -9)
    const arrow = jump.locator('.ui-icon')
    assert.equal(
      await jump.evaluate((el) => getComputedStyle(el).backgroundColor),
      await themeColor(page, '--okayeg-orange'),
    )
    assert.equal(await arrow.evaluate((el) => getComputedStyle(el).color), 'rgb(255, 255, 255)')
    assertPixels(
      (await arrow.boundingBox()).height,
      1.5 * (await jump.evaluate((el) => parseFloat(getComputedStyle(el.parentElement).fontSize))),
    )
    const jumpSize = await jump.boundingBox()
    assertPixels(jumpSize.width, 48)
    assertPixels(jumpSize.height, 48)

    await room(page, 'fern').click()
    await assertUnread(page, 'fern', false)
    await draft.fill('Fern draft')
    await messages(page, 'pond', 300, 12)
    await page.evaluate(() => window.chatReplay.deleteMessage('pond', 'pond-131'))
    await assertUnread(page, 'pond', true)
    await room(page, 'pond').click()
    await layout(page)
    await assertPlace(page, 'pond-130', -9)
    await assertUnread(page, 'pond', false)
    assert.equal(await draft.innerText(), 'Pond draft')

    const deleted = page.locator('[data-message-id="pond-131"]')
    assert.equal(await deleted.getAttribute('aria-description'), 'Deleted message')
    assert.match(await deleted.innerText(), /River[\s\S]*Message 131/)
    const muted = await deleted.evaluate((row) => {
      const body = getComputedStyle(row.querySelector('p'))
      const token = body.getPropertyValue('--color-chat-message-deleted')
      const probe = document.createElement('span')
      probe.style.color = token
      row.append(probe)
      const matches = Boolean(token.trim()) && body.color === getComputedStyle(probe).color
      probe.remove()

      return matches
    })
    assert.ok(muted, 'deleted message uses the shared muted color')

    await messages(page, 'pond', 312)
    await assertUnread(page, 'pond', true)
    await home.click()
    const otherWidth = viewport.width === 500 ? 360 : 500
    await page.setViewportSize({ width: otherWidth, height: viewport.height })
    await openResult(page, 'pond')
    await assertPlace(page, 'pond-130', -9)
    await assertUnread(page, 'pond', false)
    await home.click()
    await page.setViewportSize(viewport)
    await openResult(page, 'pond')
    await assertPlace(page, 'pond-130', -9)

    await room(page, 'fern').click()
    assert.equal(await draft.innerText(), 'Fern draft')
    await messages(page, 'pond', 313, 300)
    await room(page, 'pond').click()
    await layout(page)
    assert.equal(await timeline(page).locator('li').count(), 300)
    assert.equal(
      await timeline(page).locator('li').first().getAttribute('data-message-id'),
      'pond-313',
    )
    assert.equal(
      await firstVisibleRow(page).then((row) => row.id),
      'pond-313',
      'evicted anchor returns to the oldest row',
    )
    await assertUnread(page, 'pond', false)
    await messages(page, 'pond', 613)
    await assertUnread(page, 'pond', true)
    await jump.click()
    await layout(page)
    await assertBottom(page)
    await assertUnread(page, 'pond', false)
    await messages(page, 'pond', 614)
    await assertBottom(page)
    await assertUnread(page, 'pond', false)

    await placeRow(page, 'pond-515', -7)
    await messages(page, 'pond', 615)
    await assertUnread(page, 'pond', true)
    await timeline(page).press('End')
    await room(page, 'pond').locator('.unread').waitFor({ state: 'detached' })
    await assertBottom(page)
    await assertUnread(page, 'pond', false)

    await placeRow(page, 'pond-515', -7)
    await draft.focus()
    await room(page, 'fern').click({ button: 'right' })
    await leave.click()
    await room(page, 'fern').waitFor({ state: 'detached' })
    await assertPlace(page, 'pond-515', -7)
    assert.ok(
      await draft.evaluate((element) => element === document.activeElement),
      'background Leave restores composer focus',
    )
    assert.equal(await draft.innerText(), 'Pond draft')

    await home.click()
    await openResult(page, 'fern')
    assert.equal(await draft.innerText(), '', 'rejoined room starts with an empty draft')
    assert.equal(
      await timeline(page).locator('li').count(),
      0,
      'rejoined room starts with fresh history',
    )
    await room(page, 'fern').press('Shift+F10')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Enter')
    await room(page, 'fern').waitFor({ state: 'detached' })
    assert.ok(
      await search.evaluate((element) => element === document.activeElement),
      'active Leave focuses the Search chats button',
    )
    assert.ok(await room(page, 'pond').isVisible())

    const accountButton = page.getByRole('button', { name: 'Open Account' })
    await accountButton.focus()
    await room(page, 'pond').click({ button: 'right' })
    await leave.click()
    await room(page, 'pond').waitFor({ state: 'detached' })
    assert.ok(
      await accountButton.evaluate((element) => element === document.activeElement),
      'background Leave on Home preserves focus on the Account button',
    )
  })

  test(`stream details at ${viewport.width} × ${viewport.height}`, async (t) => {
    await verifyStreamDetails(await openDesktop(t, viewport))
  })

  test(`Kick and Twitch account popups at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport, () => {
      window.kickPublisherReplay = true
    })
    await verifyPlatformAccountPopups(page)
  })

  test(`changing Twitch accounts at ${viewport.width} × ${viewport.height}`, async (t) => {
    const page = await openDesktop(t, viewport)
    const draft = page.getByRole('textbox', { name: 'Message draft' })
    const send = page.getByRole('button', { name: 'Send message' })
    const search = page.getByRole('textbox', { name: 'Search Twitch channels' })
    const focused = (control) => control.evaluate((element) => document.activeElement === element)

    await page.evaluate(() => window.chatReplay.signOut())
    await messages(page, 'pond', 0, 90)
    await messages(page, 'fern', 0, 90)
    await room(page, 'pond').click()
    await draft.fill('Guest draft in pond')
    await placeRow(page, 'pond-25', -7)
    await room(page, 'fern').click()
    await draft.fill('Guest draft in fern')
    await placeRow(page, 'fern-42', -11)
    await messages(page, 'pond', 90)
    await messages(page, 'fern', 90)

    await page.getByRole('button', { name: 'Open Account' }).click()
    await page.getByRole('button', { name: 'Twitch accounts', exact: true }).click()
    await page.getByRole('button', { name: 'Copy sign-in link' }).click()
    await page.getByRole('button', { name: /^Sign out @/ }).waitFor()
    await page.getByRole('button', { name: 'Close Twitch accounts' }).click()
    await layout(page)
    assert.equal(await draft.innerText(), 'Guest draft in fern')
    assert.ok(await focused(draft), 'sign-in focuses the active draft')
    assert.ok(await send.isEnabled())
    await assertPlace(page, 'fern-42', -11)
    await assertUnread(page, 'fern', true)
    await assertUnread(page, 'pond', true)

    await page.getByRole('button', { name: 'Open Account' }).click()
    await page.getByRole('button', { name: 'Twitch accounts', exact: true }).click()
    await page.getByRole('button', { name: 'Remove @viewer', exact: true }).click()
    await page.getByRole('button', { name: 'Close Twitch accounts' }).click()
    await layout(page)
    assert.ok(await focused(draft), 'sign-out focuses the active draft')
    assert.ok(await send.isDisabled())
    assert.ok(await draft.isEditable())
    assert.equal(await draft.innerText(), 'Guest draft in fern')
    await assertPlace(page, 'fern-42', -11)
    await assertUnread(page, 'fern', true)
    await draft.fill('Edited while signed out')
    await messages(page, 'fern', 91)
    await messages(page, 'pond', 91)
    assert.ok(await page.locator('[data-message-id="fern-91"]').count())

    await room(page, 'pond').click()
    await layout(page)
    assert.equal(await draft.innerText(), 'Guest draft in pond')
    await assertPlace(page, 'pond-25', -7)
    assert.ok(await page.locator('[data-message-id="pond-91"]').count())
    await page.getByRole('button', { name: 'Open Home' }).click()
    await page.getByRole('button', { name: 'Search chats' }).click()
    await page.getByRole('textbox', { name: 'Twitch channel login' }).fill('po')
    await page.getByRole('button', { name: 'Sign in to search Twitch' }).click()
    await page.getByRole('button', { name: 'Copy sign-in link' }).click()
    await page.getByRole('dialog', { name: 'Twitch accounts' }).waitFor({ state: 'hidden' })
    await layout(page)
    assert.ok(await focused(search), 'sign-in from Search chats returns to the query')
    assert.equal(await search.inputValue(), 'po')
    await room(page, 'fern').click()
    assert.equal(await draft.innerText(), 'Edited while signed out')
  })
}
