export interface StreamDescription {
  title?: string
  gameName?: string
}

export interface StreamDetails extends StreamDescription {
  live?: boolean
  thumbnail?: string
  viewerCount?: number
  startedAt?: string
}

export type StreamEvent =
  | { kind: 'stream-watch'; active: boolean }
  | { kind: 'stream-online'; streamId: string }

interface Observation<T> {
  value: T
  order: number
}

type Sample<T> = Observation<T> & { expires: number }

function rememberText(
  previous: Observation<string> | undefined,
  value: string | undefined,
  order: number,
) {
  const text = value?.trim()

  if (!text || (previous && previous.order > order)) return previous

  return { value: text, order }
}

// The title and game describe the current or last broadcast. Only status and audience expire.
export class ChannelStream {
  refreshAt = 0
  discardAt = 0
  membershipId?: string
  categoryChangeNotifications = false
  watchingStarts = false
  lastReadLive?: boolean
  pendingStart?: string
  eventOrder = 0
  private search?: Sample<boolean>
  private stream?: Sample<Pick<StreamDetails, 'viewerCount' | 'thumbnail' | 'startedAt'>>
  private title?: Observation<string>
  private game?: Observation<string>
  private checkedInfo = false

  get needsInfo() {
    return !this.checkedInfo && (!this.title || !this.game)
  }

  needsRefresh(hidden: boolean) {
    if (hidden && !this.membershipId) return false
    if (!this.watchingStarts || this.lastReadLive === undefined) return true

    return this.lastReadLive && (!hidden || this.categoryChangeNotifications)
  }

  private describe(description: StreamDescription, order: number) {
    this.title = rememberText(this.title, description.title, order)
    this.game = rememberText(this.game, description.gameName, order)
  }

  fromSearch(result: StreamDescription & { isLive?: boolean }, order: number, expires: number) {
    this.discardAt = Math.max(this.discardAt, expires)
    this.describe(result, order)

    if (result.isLive === undefined || (this.search && this.search.order > order)) return
    if (result.isLive === false && this.stream) {
      if (this.stream.order > order) return

      this.stream = undefined
    }

    this.search = { value: result.isLive, order, expires }
  }

  fromStreams(row: StreamDetails | undefined, order: number, expires: number) {
    this.discardAt = Math.max(this.discardAt, expires)
    this.stream = undefined

    if (!row) return

    this.describe(row, order)

    if (this.search?.value === false) {
      if (this.search.order > order) return

      this.search = undefined
    }

    this.stream = {
      value: { viewerCount: row.viewerCount, thumbnail: row.thumbnail, startedAt: row.startedAt },
      order,
      expires,
    }
  }

  fromChannelInfo(row: StreamDescription | undefined, order: number) {
    this.checkedInfo = true

    if (row) this.describe(row, order)
  }

  details(now: number, refreshing: boolean): StreamDetails {
    const stream =
      this.stream && (refreshing || this.stream.expires > now) ? this.stream : undefined
    const search =
      this.search && (refreshing || this.search.expires > now) ? this.search : undefined

    return {
      live: stream ? true : search?.value,
      viewerCount: stream?.value.viewerCount,
      thumbnail: stream?.value.thumbnail,
      startedAt: stream?.value.startedAt,
      title: this.title?.value,
      gameName: this.game?.value,
    }
  }

  nextExpiry(now: number) {
    const search = this.search?.expires ?? 0
    const stream = this.stream?.expires ?? 0

    return Math.min(search > now ? search : Infinity, stream > now ? stream : Infinity)
  }
}
