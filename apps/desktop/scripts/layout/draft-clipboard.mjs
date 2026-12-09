export function pasteText(draft, text) {
  return draft.evaluate((field, text) => {
    const clipboardData = new DataTransfer()
    clipboardData.setData('text/plain', text)
    field.dispatchEvent(
      new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }),
    )
  }, text)
}

export function copySelection(draft) {
  return draft.evaluate((field) => {
    const clipboardData = new DataTransfer()
    field.dispatchEvent(
      new ClipboardEvent('copy', { clipboardData, bubbles: true, cancelable: true }),
    )
    return clipboardData.getData('text/plain')
  })
}

export async function copyDraft(draft) {
  await draft.press('Control+a')
  return copySelection(draft)
}
