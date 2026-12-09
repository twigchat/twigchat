import type { VueWrapper } from '@vue/test-utils'

export function draftField(view: VueWrapper) {
  const field = view.get<HTMLElement>('[role="textbox"][aria-label="Message draft"]')

  return {
    element: field.element,
    get text() {
      const content = document.createElement('div')
      content.append(field.element.cloneNode(true))

      for (const image of content.querySelectorAll('img')) image.replaceWith(image.alt)

      return content.textContent
    },
    get readOnly() {
      return field.attributes('aria-readonly') === 'true'
    },
    async fill(text: string) {
      field.element.textContent = text
      await field.trigger('input')
    },
  }
}
