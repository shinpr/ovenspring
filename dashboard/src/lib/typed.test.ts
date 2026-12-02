import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { typed, unmarked, written } from './typed.tsx'

it('marks a command as keyboard input and leaves the surrounding text intact', () => {
  expect(renderToStaticMarkup(typed('Run `gh auth login` to sign in.'))).toBe(
    'Run <kbd>gh auth login</kbd> to sign in.'
  )
})

it('renders each inline code span in an agent message', () => {
  expect(renderToStaticMarkup(written('Use `profiles.mjs` for the `profile` input.'))).toBe(
    'Use <code>profiles.mjs</code> for the <code>profile</code> input.'
  )
})

it('leaves the words of inline code without its backticks', () => {
  expect(unmarked('List each `profile` value')).toBe('List each profile value')
})
