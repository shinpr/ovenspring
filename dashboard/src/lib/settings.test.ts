import { describe, expect, it } from 'vitest'
import type { RoleConfig } from '../api/types.gen.ts'
import { futureRuns, rolePath } from './settings.ts'

const saved = (change: Partial<RoleConfig>): RoleConfig => ({
  cli: 'claude',
  model: 'claude-opus-5-5',
  effort: 'medium',
  skills: [],
  append: '',
  ...change,
})

const ran = { cli: 'claude', model: 'claude-opus-5-5', effort: 'medium' } as const

describe('futureRuns', () => {
  it('reads every recorded value saved as it ran as the same', () => {
    expect(futureRuns(ran, saved({}))).toEqual({
      same: ['cli', 'model', 'effort'],
      changed: [],
      defaultModel: null,
    })
  })

  it('names a changed model and effort with their saved values, a default as null', () => {
    expect(futureRuns(ran, saved({ model: 'claude-sonnet-5-5', effort: null }))).toEqual({
      same: ['cli'],
      changed: [
        { setting: 'model', now: 'claude-sonnet-5-5' },
        { setting: 'effort', now: null },
      ],
      defaultModel: null,
    })
  })

  it('under another CLI names every saved value and claims nothing the same', () => {
    expect(futureRuns(ran, saved({ cli: 'codex', model: 'gpt-5.5', effort: 'medium' }))).toEqual({
      same: [],
      changed: [
        { setting: 'cli', now: 'codex' },
        { setting: 'model', now: 'gpt-5.5' },
        { setting: 'effort', now: 'medium' },
      ],
      defaultModel: null,
    })
  })

  it.each([
    ['the model the run reported', 'claude-opus-5-5'],
    ['no model, when the run named none', null],
  ])('a model left to the default is never the same as %s', (_, model) => {
    expect(futureRuns({ ...ran, model }, saved({ model: null }))).toEqual({
      same: ['cli', 'effort'],
      changed: [],
      defaultModel: { ran: model },
    })
  })
})

describe('rolePath', () => {
  it('names the role and the run the owner came from', () => {
    expect(rolePath('agents', 'reviewer', 'code-review-3.1')).toBe(
      '/settings/agents?role=reviewer&run=code-review-3.1'
    )
  })
})
