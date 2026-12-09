// Both vertical lists keep keyboard focus in the editor while a choice is active.
export function suggestionKey(event: KeyboardEvent, index: number, count: number) {
  if (
    !count ||
    event.isComposing ||
    event.keyCode === 229 ||
    event.ctrlKey ||
    event.altKey ||
    event.metaKey ||
    event.shiftKey
  )
    return

  switch (event.key) {
    case 'ArrowDown':
    case 'ArrowUp':
      event.preventDefault()
      return (index + (event.key === 'ArrowDown' ? 1 : -1) + count) % count
    case 'Tab':
    case 'Enter':
      event.preventDefault()
      return 'pick'
    case 'Escape':
      event.preventDefault()
      return 'close'
  }
}
