import { globSync, readFileSync } from 'node:fs'
import { normalize } from 'node:path'
import { generate, lexer, parse, walk } from 'css-tree'
import { parse as parseVue } from 'vue/compiler-sfc'

const tokensFile = normalize('src/styles/tokens.css')
const colorFunctions = new Set([
  'rgb',
  'rgba',
  'hsl',
  'hsla',
  'hwb',
  'lab',
  'lch',
  'oklab',
  'oklch',
  'color',
  'color-mix',
  'device-cmyk',
])

function requiresColorToken(node) {
  if (node.type === 'Function') {
    return colorFunctions.has(node.name.toLowerCase())
  }

  if (node.type === 'Hash') {
    return lexer.matchType('hex-color', node).matched
  }

  if (node.type === 'Identifier') {
    return lexer.matchType('named-color', node).matched
  }

  return false
}

function checkCss(file, source, line = 1, context = 'stylesheet') {
  const css = parse(source, { context, line, positions: true, parseCustomProperty: true })

  walk(css, {
    visit: 'Declaration',
    enter(declaration) {
      const grammar = lexer.matchDeclaration(declaration)

      walk(declaration.value, (node) => {
        if (!requiresColorToken(node)) {
          return
        }

        // A name such as "tan" can also be a font family or an animation name.
        if (grammar.matched && !grammar.isType(node, 'color')) {
          return
        }

        console.error(
          `${file}:${node.loc.start.line}  ${declaration.property} uses ${generate(node)}. Use a color token from ${tokensFile}.`,
        )
        process.exitCode = 1

        return walk.skip
      })
    },
  })
}

function checkInlineStyles(file, element) {
  for (const prop of element.props ?? []) {
    if (prop.name === 'style' && prop.value) {
      checkCss(file, prop.value.content, prop.value.loc.start.line, 'declarationList')
    }
  }

  for (const child of element.children ?? []) {
    checkInlineStyles(file, child)
  }
}

for (const file of globSync('src/**/*.{css,vue}')) {
  if (normalize(file) === tokensFile) {
    continue
  }

  const source = readFileSync(file, 'utf8')

  if (file.endsWith('.css')) {
    checkCss(file, source)

    continue
  }

  const { descriptor } = parseVue(source, { filename: file })

  for (const style of descriptor.styles) {
    checkCss(file, style.content, style.loc.start.line)
  }

  if (descriptor.template?.ast) {
    checkInlineStyles(file, descriptor.template.ast)
  }
}
