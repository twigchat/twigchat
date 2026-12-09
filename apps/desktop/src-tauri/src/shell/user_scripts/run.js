function runUserScript(rules, name, source) {
  const { protocol, hostname, pathname, search } = location
  if (protocol !== 'https:' && protocol !== 'http:') return
  const host = hostname.toLowerCase().replace(/\.$/, '')
  if (host === 'localhost' || host.endsWith('.localhost') || host === '127.0.0.1') return
  if (rules.noframes && self !== top) return

  function matches(pattern) {
    if (pattern === '<all_urls>') return true
    const [, scheme, domain, path] = /^(.*?)\:\/\/([^/]+)(\/.*)$/.exec(pattern)
    if (scheme !== '*' && scheme + ':' !== protocol) return false
    const base = domain.toLowerCase().replace(/^\*\./, '')
    if (domain !== '*' && host !== base && !(domain.startsWith('*.') && host.endsWith('.' + base)))
      return false
    const wildcard = path
      .split('*')
      .map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
      .join('.*')
    return new RegExp('^' + wildcard + '$').test(pathname + search)
  }

  if (!rules.matches.some(matches) || rules.excludes.some(matches)) return
  try {
    const script = new Function(source)
    const run = () => {
      try {
        script.call(window)
      } catch (error) {
        console.error(name, error)
      }
    }
    if (rules.runAt === 'document-start') run()
    else
      document.addEventListener(
        'DOMContentLoaded',
        () => {
          if (rules.runAt === 'document-end') run()
          else setTimeout(run, 0)
        },
        { once: true },
      )
  } catch (error) {
    console.error(name, error)
  }
}
