// Merge and review: who merges into which branch, the kinds of change a person reviews, what is
// held by path, and the review bots agents answer.

import { useRef } from 'react'
import { flushSync } from 'react-dom'
import type { Approval, Config, MergeBy, MergingSection, Settings } from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { RadioGroup } from '../../components/Choices/Choices.tsx'
import {
  controlClass,
  Field,
  growClass,
  LineInput,
  monoControlClass,
} from '../../components/Field/Field.tsx'
import { Part } from '../../components/Part/Part.tsx'
import styles from './Settings.module.css'
import { type Reasons, type Save, TaskForm, useTask } from './TaskForm.tsx'

/** One kind of change a person reviews, by an id its refusals and focus keep while others go. */
interface Kind {
  id: number
  name: string
  description: string
}

interface MergingDraft {
  mergeBy: MergeBy
  branch: string
  /** The id the next added kind gets; a removed kind's id is never reused. */
  next: number
  kinds: readonly Kind[]
  /** Each category's path patterns, one per line as typed. */
  held: Readonly<Record<string, string>>
  bots: string
}

/** The categories held by path, with an example pattern. */
const CATEGORIES: ReadonlyArray<{ category: Approval; name: string; example: string }> = [
  { category: 'schema', name: 'Schema', example: 'db/migrations/**' },
  { category: 'external-connection', name: 'External connections', example: 'src/clients/**' },
  { category: 'infrastructure', name: 'Infrastructure', example: 'terraform/**' },
  { category: 'ci', name: 'CI', example: '.github/workflows/**' },
  { category: 'external-contract', name: 'External contracts', example: 'openapi/**' },
]

const lines = (text: string): string[] =>
  text
    .split('\n')
    .map((l) => l.trim())
    .filter((l) => l !== '')

function mergingDraft(config: Config): MergingDraft {
  const kinds = Object.entries(config.person_reviews).map(([name, description], id) => ({
    id,
    name,
    description,
  }))
  return {
    mergeBy: config.merge.by,
    branch: config.repo.base_branch,
    next: kinds.length,
    kinds,
    held: Object.fromEntries(
      CATEGORIES.map(({ category }) => [category, (config.held[category]?.paths ?? []).join('\n')])
    ),
    bots: config.review.bots.join('\n'),
  }
}

/** The kinds as they are saved: trimmed, with entirely blank ones left out. */
function entered(kinds: readonly Kind[]): Kind[] {
  return kinds
    .map((k) => ({ ...k, name: k.name.trim(), description: k.description.trim() }))
    .filter((k) => k.name !== '' || k.description !== '')
}

/** The `name` each kind's Name control carries, so Add and Remove can move the focus to one. */
const KIND_NAME = 'kind-name'
const nameKey = (id: number): string => `kind.${id}.name`
const descriptionKey = (id: number): string => `kind.${id}.description`

/** Why each entered kind cannot be saved, by the field it is about. */
function kindRefusals(kinds: readonly Kind[]): Reasons {
  const found: Record<string, string> = {}
  const names = new Set<string>()
  for (const { id, name, description } of kinds) {
    if (name === '') {
      found[nameKey(id)] = 'Give this kind a name.'
    } else if (names.has(name)) {
      found[nameKey(id)] = 'Use a different name for each kind.'
    }
    if (description === '') {
      found[descriptionKey(id)] = 'Describe the changes this kind covers.'
    }
    names.add(name)
  }
  return found
}

function mergingSection(draft: MergingDraft): MergingSection {
  return {
    baseBranch: draft.branch.trim(),
    mergeBy: draft.mergeBy,
    held: Object.fromEntries(
      CATEGORIES.flatMap(({ category }) => {
        const paths = lines(draft.held[category] ?? '')
        return paths.length === 0 ? [] : [[category, paths]]
      })
    ),
    personReviews: Object.fromEntries(entered(draft.kinds).map((k) => [k.name, k.description])),
    bots: lines(draft.bots),
  }
}

/** What a draft saves, with the kinds in order and as pairs, so a half-entered kind counts. */
function saves(draft: MergingDraft): string {
  const { baseBranch, mergeBy, held, bots } = mergingSection(draft)
  const kinds = entered(draft.kinds).map((k) => [k.name, k.description])
  return JSON.stringify({ baseBranch, mergeBy, held, bots, kinds })
}

const sameMerging = (a: MergingDraft, b: MergingDraft): boolean => saves(a) === saves(b)

const OWNED = /^(kind\.|held\.|repo\.|merge\.|review\.)/

interface Props {
  settings: Settings
  save: Save
  onEdited: (edited: boolean) => void
}

export function MergingTask({ settings, save, onEdited }: Props) {
  const config = settings.config
  const task = useTask({ saved: mergingDraft(config), same: sameMerging, onEdited })
  const { draft, errors } = task
  const set = (change: Partial<MergingDraft>): void => task.change({ ...draft, ...change })
  const kindsList = useRef<HTMLDivElement>(null)
  const addButton = useRef<HTMLButtonElement>(null)
  const names = (): HTMLTextAreaElement[] =>
    Array.from(kindsList.current?.querySelectorAll(`textarea[name="${KIND_NAME}"]`) ?? [])
  // The draft is rendered before the focus moves, so it finds the kinds as they now are.
  const add = (): void => {
    flushSync(() =>
      set({
        next: draft.next + 1,
        kinds: [...draft.kinds, { id: draft.next, name: '', description: '' }],
      })
    )
    names().at(-1)?.focus()
  }
  const remove = (id: number, index: number): void => {
    flushSync(() => set({ kinds: draft.kinds.filter((k) => k.id !== id) }))
    const left = names()
    ;(left[index] ?? left[index - 1] ?? addButton.current)?.focus()
  }
  const manual = draft.mergeBy === 'owner'
  const moves = draft.branch.trim() !== config.repo.base_branch
  const heldCount = CATEGORIES.filter(
    ({ category }) => lines(draft.held[category] ?? '').length > 0
  ).length
  const heldRefused = Object.keys(errors).some((key) => key.startsWith('held.'))
  return (
    <TaskForm
      name="Merge and review"
      edited={task.edited}
      saving={task.saving}
      saveLabel={moves ? 'Check and save' : 'Save changes'}
      savingLabel={moves ? 'Checking…' : 'Saving…'}
      cancelLabel="Cancel"
      outcome={task.outcome}
      onSave={() =>
        task.submit(
          async () => {
            const refused = kindRefusals(entered(draft.kinds))
            return Object.keys(refused).length > 0
              ? refused
              : save('merging', mergingSection(draft))
          },
          (key) => OWNED.test(key)
        )
      }
      onCancel={task.cancel}
    >
      <Part title="Who merges">
        <RadioGroup
          legend="Who merges"
          legendHidden
          value={draft.mergeBy}
          options={[
            {
              value: 'owner',
              label: 'You',
              hint: 'Get a notice when each pull request is ready. Merge it on GitHub yourself.',
            },
            {
              value: 'factory',
              label: 'The factory',
              hint: 'Merge the exact commit that passed once all approvals are in.',
            },
          ]}
          onChange={(mergeBy) => set({ mergeBy })}
        />
        <p className={styles['explain']}>
          GitHub’s required checks and approvals still apply. The next merge check after saving uses
          the new choice, so choosing the factory can merge a pull request that is already open,
          including one for working agreements.
        </p>
        <Field
          label="Base branch"
          hint="Issue branches start here and merge back here. GitHub checks a new branch before saving."
          error={errors['repo.base_branch']}
        >
          {(control) => (
            <input
              {...control}
              className={controlClass}
              spellCheck={false}
              value={draft.branch}
              onChange={(e) => set({ branch: e.target.value })}
            />
          )}
        </Field>
      </Part>
      <Part title="Changes a person reviews">
        <p className={styles['explain']}>
          {manual
            ? 'The ready notice names matching changes.'
            : 'The factory waits for your approval of the commit on each match.'}{' '}
          Applies from the next run.
        </p>
        <div ref={kindsList} className={styles['kinds']}>
          {draft.kinds.map((kind, index) => (
            <fieldset key={kind.id} className={styles['kind']}>
              <legend className={styles['hidden']}>Review kind {index + 1}</legend>
              <Field label="Name" error={errors[nameKey(kind.id)]} className={styles['kindName']}>
                {(control) => (
                  <LineInput
                    {...control}
                    name={KIND_NAME}
                    className={controlClass}
                    value={kind.name}
                    onChange={(name) =>
                      set({
                        kinds: draft.kinds.map((k) => (k.id === kind.id ? { ...k, name } : k)),
                      })
                    }
                  />
                )}
              </Field>
              <Field
                label="Changes covered"
                error={errors[descriptionKey(kind.id)]}
                className={styles['kindName']}
              >
                {(control) => (
                  <textarea
                    {...control}
                    className={`${controlClass} ${growClass} ${styles['covered']}`}
                    rows={1}
                    value={kind.description}
                    onChange={(e) =>
                      set({
                        kinds: draft.kinds.map((k) =>
                          k.id === kind.id ? { ...k, description: e.target.value } : k
                        ),
                      })
                    }
                  />
                )}
              </Field>
              <Button
                className={styles['remove']}
                aria-label={`Remove kind ${index + 1}`}
                onClick={() => remove(kind.id, index)}
              >
                Remove
              </Button>
            </fieldset>
          ))}
        </div>
        <Button ref={addButton} className={styles['startAction']} onClick={add}>
          Add review kind
        </Button>
      </Part>
      <Part title="Factory approvals">
        {manual && (
          <p className={styles['explain']}>
            You merge every pull request. These rules apply only when the factory merges.
          </p>
        )}
        <p>
          <b>Always held for you</b> · Changes to <code>.ovenspring/</code>, the working agreements,
          the knowledge, <code>AGENTS.md</code> or <code>CLAUDE.md</code>, plus any of the five
          categories below that a design declares.
        </p>
        <details className={styles['disclosure']} open={heldRefused || undefined}>
          <summary>
            Also hold by file path · {heldCount} of {CATEGORIES.length} categories
          </summary>
          <div className={styles['disclosed']}>
            <p className={styles['explain']}>
              Catch changes a design missed. Enter one pattern per line. <code>*</code> stays within
              a folder and <code>**</code> crosses folders.
            </p>
            {CATEGORIES.map(({ category, name, example }) => (
              <Field key={category} label={name} error={errors[`held.${category}.paths`]}>
                {(control) => (
                  <textarea
                    {...control}
                    className={`${monoControlClass} ${growClass}`}
                    rows={2}
                    placeholder={`e.g. ${example}`}
                    value={draft.held[category] ?? ''}
                    onChange={(e) => set({ held: { ...draft.held, [category]: e.target.value } })}
                  />
                )}
              </Field>
            ))}
          </div>
        </details>
      </Part>
      <Part title="Review bots">
        <Field
          label="GitHub accounts, one per line"
          hint="Agents answer these bots and anyone with write access, such as ai-reviewer[bot]."
          error={errors['review.bots']}
        >
          {(control) => (
            <textarea
              {...control}
              className={`${monoControlClass} ${growClass}`}
              rows={2}
              value={draft.bots}
              onChange={(e) => set({ bots: e.target.value })}
            />
          )}
        </Field>
      </Part>
    </TaskForm>
  )
}
