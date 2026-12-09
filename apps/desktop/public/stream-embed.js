const player = URL.parse(new URLSearchParams(location.search).get('player') ?? '')
if (player && !player.username && !player.password) {
  const twitch = player.origin === 'https://player.twitch.tv' ||
    (player.origin === 'https://clips.twitch.tv' && player.pathname === '/embed')
  const kick = player.origin === 'https://player.kick.com' && /^\/[^/]+\/?$/.test(player.pathname)
  if (twitch) player.searchParams.set('parent', location.hostname)
  if (twitch || kick) document.querySelector('iframe').src = player.href
}
