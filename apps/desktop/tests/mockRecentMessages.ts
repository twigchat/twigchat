import { vi } from 'vitest'

const fetchOther = globalThis.fetch
vi.stubGlobal('fetch', (input: string | URL | Request, init?: RequestInit) => {
  const url = input instanceof Request ? input.url : String(input)
  if (url.startsWith('https://recent-messages.robotty.de/api/'))
    return Promise.resolve(Response.json({ messages: [] }))

  return fetchOther(input, init)
})
