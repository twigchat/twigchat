// All identities, artwork, counters and messages in the design gallery are local fixtures.
export function seedWorkspace() {
  const save = (key, value) => localStorage.setItem(key, JSON.stringify(value))
  save('notepad', {
    '!map': 'The footbridge is just north of the mill.',
    '!gg': 'Good game everyone!',
    '!lurk': 'Listening while I work.',
  })
  save('chatFilters', { users: ['sample_bot'], terms: ['plot spoiler'], weebFilter: true })
  function catalogue(entries) {
    return Object.fromEntries(
      entries.map(([name, glyph]) => [
        name,
        {
          id: name,
          src: '/replay/icon-' + glyph.codePointAt(0).toString(16),
          width: 32,
          height: 32,
        },
      ]),
    )
  }
  window.replayAudience = 4312
  window.rankingReplay = {
    read: () => ({}),
    rooms: {
      51: catalogue([
        ['Koi', '🐟'],
        ['Wave', '👋'],
        ['4House', '🏡'],
        ['Lotus', '🪷'],
        ['Campfire', '🔥'],
        ['Moon', '🌙'],
        ['Salute', '🫡'],
        ['RiverFrog', '🐸'],
      ]),
    },
  }
  window.betterTtvReplay = {
    51: catalogue([
      ['GoldStar', '🌟'],
      ['Heart', '💚'],
      ['Lurk', '👀'],
      ['Bee', '🐝'],
    ]),
  }
  window.frankerFaceZReplay = {
    51: catalogue([
      ['Flower', '🌼'],
      ['Duck', '🦆'],
      ['Mushroom', '🍄'],
    ]),
  }
  window.viewerEmoteLookup = () => ({})
  const days = [28, 12, 0, 35, 18, 5, 24].map((count, i) => ({
    date: '2026-11-' + (30 - i),
    count,
  }))
  window.statisticsReplay = {
    days,
    focusedTime: {
      byChannel: { 51: { login: 'pond', ms: 10800000 }, 72: { login: 'fern', ms: 3780000 } },
      earlierMs: 0,
    },
    messagesByDay: Object.fromEntries(days.map((day) => [day.date, day.count])),
    favoriteEmotes: [
      { name: 'Koi', count: 18 },
      { name: 'Wave', count: 12 },
      { name: '4House', count: 7 },
    ],
  }
  window.avatarReplay = {
    read: (ids) => ({ avatars: Object.fromEntries(ids.map((id) => [id, '/replay/avatar-' + id])) }),
  }
  window.badgeReplay = {
    read: () => ({
      'moderator/1': { title: 'Moderator', src: '/replay/mod' },
      'vip/1': { title: 'VIP', src: '/replay/vip' },
    }),
  }
}

export function seedConversation() {
  const people = [
    ['River', '19', '#a6d9fc'],
    ['Moss', '22', '#b7dd73'],
    ['Fern', '72', '#e7acbe'],
    ['Brook', '1', '#ddbbee'],
  ]
  const script = [
    'Caught the start this time!',
    'The light in this part of the valley is so good.',
    'Evening everyone! Koi',
    'Anyone else taking the river route today?',
    'Just unlocked the old mill.',
    'Watch the little fish near the rocks.',
    'Wait, is that a second bridge?',
    'Yep! Follow the path behind the willow.',
    'This is my first spring here.',
    'The rain makes the valley sound different.',
    'Love this spot 4House',
    'I marked both routes on the map.',
    'Which side of the footbridge has the hidden chest?',
    'Left bank. Look for the patch of purple flowers.',
    'Thanks @Moss, found the flowers!',
    'Wave Koi',
    'That sunset was worth the detour.',
    "There's another one past the mill.",
    'Perfect, adding that to my route.',
    'Meet back here at dusk?',
  ]
  const thread = [12, 13, 14, 17, 18]
  script.forEach((text, i) => {
    const [senderName, senderId, senderColor] = people[i % people.length]
    const previous = i === 14 ? 13 : 12
    const replyParent =
      thread.includes(i) && i !== 12
        ? {
            id: 'line-' + previous,
            text: script[previous],
            senderName: people[previous % people.length][0],
            threadId: 'line-12',
          }
        : undefined
    window.chatReplay.publish('pond', {
      kind: 'message',
      id: 'line-' + i,
      senderName,
      senderLogin: senderName.toLowerCase(),
      senderId,
      senderColor,
      timestamp: new Date(Date.UTC(2026, 10, 30, 18, 20 + i)).toISOString(),
      text,
      replyParent,
      fragments: [{ kind: 'text', text }],
      badges: i % 4 === 0 ? ['moderator/1'] : i % 4 === 2 ? ['vip/1'] : [],
      highlight: i === 8 ? 'first-message' : undefined,
    })
  })
}

function artwork(path) {
  const icon = /icon-([a-f0-9]+)$/.exec(path)
  const avatars = {
    19: ['#264961', '🌊'],
    22: ['#465c3a', '🌱'],
    72: ['#613e58', '🌸'],
    1: ['#4b4266', '🌙'],
    51: ['#385a56', '🐟'],
  }
  const [fill, glyph] =
    (icon && ['transparent', String.fromCodePoint(parseInt(icon[1], 16))]) ??
    avatars[path.split('avatar-')[1]] ??
    (path.endsWith('/mod')
      ? ['#257848', '⚔']
      : path.endsWith('/vip')
        ? ['#933d78', '◆']
        : [
            'transparent',
            path.includes('house')
              ? '🏡'
              : path.includes('wave')
                ? '👋'
                : path.includes('Kappa')
                  ? '🐸'
                  : '🐟',
          ])
  return (
    '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" rx="8" fill="' +
    fill +
    '"/><text x="24" y="34" text-anchor="middle" fill="white" font-size="29">' +
    glyph +
    '</text></svg>'
  )
}

const landscape =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360" preserveAspectRatio="xMidYMid slice"><rect width="640" height="360" fill="#ecbb93"/><circle cx="460" cy="112" r="44" fill="#ffdeb4"/><path d="M0 148L98 76l102 61 74-38 140 68 96-45 130 27v211H0" fill="#71847d"/><path d="M0 174l110-60 140 63 68-32 151 39 171-32v208H0" fill="#435c50"/><path d="M0 216q136-45 274-7t366-16v167H0" fill="#698981"/><path d="M0 293l160-16 96-39-79 51L0 331zm374-74 98-10-23 5zm-49 61 223-16-68 10z" fill="#a2afa1"/></svg>'

export async function fixtureResponse(route) {
  const url = new URL(route.request().url())
  if (url.hostname === 'bestlogs.lurkology.com') {
    const messages = [
      'The river route opens after the first spring.',
      'I left a marker near the mill.',
      'See you at the footbridge!',
    ].map((text, i) => ({ id: 'archive-' + i, text, timestamp: '2026-11-30T18:0' + i + ':00Z' }))
    return route.fulfill({
      json:
        url.pathname === '/list'
          ? { availableLogs: [{ year: '2026', month: '11' }] }
          : { messages },
    })
  }
  if (url.hostname === 'player.twitch.tv')
    return route.fulfill({
      contentType: 'text/html',
      body:
        '<body style="margin:0;display:grid;height:100vh;background:#435c50">' +
        landscape +
        '</body>',
    })
  if (url.pathname.startsWith('/replay/') || url.protocol === 'https:')
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: url.pathname.includes('previews-ttv') ? landscape : artwork(url.pathname),
    })
  return route.continue()
}
