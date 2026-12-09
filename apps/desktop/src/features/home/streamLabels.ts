import type { StreamDetails } from './channelStream'

const fullNumber = new Intl.NumberFormat('en-US')
export const compactAudience = new Intl.NumberFormat('en-US', {
  notation: 'compact',
  maximumFractionDigits: 1,
})

export function streamLabels(channelName: string, stream?: StreamDetails) {
  const live = stream?.live
  const status = live === undefined ? undefined : live ? 'Live' : 'Offline'
  const viewers = stream?.viewerCount
  const unit = viewers === 1 ? 'viewer' : 'viewers'
  const count = viewers != null ? `${fullNumber.format(viewers)} ${unit}` : undefined
  const compactCount = viewers != null ? compactAudience.format(viewers).toLowerCase() : undefined
  const subtitle = [stream?.title, stream?.gameName].filter(Boolean).join(', ')
  const description = [status, count, subtitle].filter(Boolean).join(', ')
  const tooltip = [channelName, stream?.title, stream?.gameName].filter(Boolean).join('\n')

  return { status, count, compactCount, subtitle, description, tooltip } as const
}
