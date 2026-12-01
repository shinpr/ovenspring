import { useId, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import type { Approval, Config } from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { controlClass, Field } from '../../components/Field/Field.tsx'
import { type Reasons, SettingRow } from '../../components/SettingRow/SettingRow.tsx'
import styles from './Settings.module.css'

/** Each kind's description, by its name. */
type Kinds = Config['person_reviews']

interface Kind {
  id: number
  name: string
  description: string
}

interface Draft {
  /** The id the next added kind gets; a removed kind's id, and so its refusals, is never reused. */
  next: number
  kinds: readonly Kind[]
}

function withBlank({ next, kinds }: Draft): Draft {
  return { next: next + 1, kinds: [...kinds, { id: next, name: '', description: '' }] }
}

function draftOf(saved: Kinds): Draft {
  const kinds = Object.entries(saved).map(([name, description], id) => ({ id, name, description }))
  const draft = { next: kinds.length, kinds }
  return kinds.length === 0 ? withBlank(draft) : draft
}

const nameKey = (id: number): string => `name-${id}`
const descriptionKey = (id: number): string => `description-${id}`

/** Why each of the trimmed `kinds` cannot be saved, by the key of the field it is about. */
function refusals(kinds: readonly Kind[], factoryCategories: readonly Approval[]): Reasons {
  const found: Record<string, string> = {}
  const names = new Set<string>()
  for (const { id, name, description } of kinds) {
    if (name === '') {
      found[nameKey(id)] = 'The name is missing. Enter a name for this kind of change.'
    } else if (factoryCategories.includes(name)) {
      found[nameKey(id)] =
        `\`${name}\`: give it a name of your own; the factory's own categories are held by path.`
    } else if (names.has(name)) {
      found[nameKey(id)] = 'Another kind already has this name. Enter a different name.'
    }
    if (description === '') {
      found[descriptionKey(id)] =
        'The description is missing. Describe which changes this kind covers.'
    }
    names.add(name)
  }
  return found
}

interface GroupProps {
  kind: Kind
  /** Its position in the form, from 1. */
  number: number
  reasons: Reasons
  onChange: (change: Partial<Omit<Kind, 'id'>>) => void
  onRemove: () => void
}

function KindGroup({ kind, number, reasons, onChange, onRemove }: GroupProps) {
  const title = useId()
  return (
    <fieldset className={styles['kind']} aria-labelledby={title}>
      <div className={styles['kindHead']}>
        <span className={styles['kindTitle']} id={title}>
          Kind {number}
        </span>
        <Button variant="link" aria-label={`Remove kind ${number}`} onClick={onRemove}>
          Remove
        </Button>
      </div>
      <Field label="Name" hint="A short name, such as payments." error={reasons[nameKey(kind.id)]}>
        {(control) => (
          <input
            {...control}
            className={controlClass}
            type="text"
            value={kind.name}
            onChange={(e) => onChange({ name: e.target.value })}
          />
        )}
      </Field>
      <Field
        label="Description"
        hint="The changes it covers, such as how customers are charged or refunded."
        error={reasons[descriptionKey(kind.id)]}
      >
        {(control) => (
          <textarea
            {...control}
            className={controlClass}
            rows={2}
            value={kind.description}
            onChange={(e) => onChange({ description: e.target.value })}
          />
        )}
      </Field>
    </fieldset>
  )
}

interface Props {
  /** What naming a kind changes, in one line. */
  what: string
  saved: Kinds
  /** The names the owner's kinds cannot use. */
  factoryCategories: readonly Approval[]
  onSave: (kinds: Kinds) => Promise<Reasons>
}

/** The kinds of change a person reviews, each with its name and what it covers. */
export function PersonReviewsRow({ what, saved, factoryCategories, onSave }: Props) {
  const [draft, setDraft] = useState<Draft>({ next: 0, kinds: [] })
  const groups = useRef<HTMLDivElement>(null)
  const addButton = useRef<HTMLButtonElement>(null)
  // Each kind's Name is its only `input`; its Description is a `textarea`.
  const nameInputs = (): HTMLInputElement[] =>
    Array.from(groups.current?.querySelectorAll('input') ?? [])
  // The draft is rendered before the focus moves, so the focus finds the kinds as they now are.
  const add = (): void => {
    flushSync(() => setDraft(withBlank))
    nameInputs().at(-1)?.focus()
  }
  const remove = (id: number, index: number): void => {
    flushSync(() =>
      setDraft(({ next, kinds }) => ({ next, kinds: kinds.filter((k) => k.id !== id) }))
    )
    const names = nameInputs()
    const target = names[index] ?? names[index - 1] ?? addButton.current
    target?.focus()
  }
  const entries = Object.entries(saved)
  return (
    <SettingRow
      name="Changes a person reviews"
      what={what}
      summary={
        entries.length === 0 ? (
          <span className={styles['muted']}>None</span>
        ) : (
          entries.map(([name, description]) => (
            <div key={name} className={styles['line']}>
              <b>{name}</b>: {description}
            </div>
          ))
        )
      }
      onOpen={() => setDraft(draftOf(saved))}
      onSave={async () => {
        const kinds = draft.kinds
          .map(({ id, name, description }) => ({
            id,
            name: name.trim(),
            description: description.trim(),
          }))
          .filter(({ name, description }) => name !== '' || description !== '')
        const refused = refusals(kinds, factoryCategories)
        return Object.keys(refused).length > 0
          ? refused
          : onSave(Object.fromEntries(kinds.map((k) => [k.name, k.description])))
      }}
      // Removed kinds' keys too, so their refusals do not move under the buttons.
      fields={Array.from({ length: draft.next }, (_, id) => [
        nameKey(id),
        descriptionKey(id),
      ]).flat()}
    >
      {(reasons, changed) => (
        <>
          <div ref={groups}>
            {draft.kinds.map((kind, index) => (
              <KindGroup
                key={kind.id}
                kind={kind}
                number={index + 1}
                reasons={reasons}
                onChange={(change) =>
                  setDraft(({ next, kinds }) => ({
                    next,
                    kinds: kinds.map((k) => (k.id === kind.id ? { ...k, ...change } : k)),
                  }))
                }
                onRemove={() => {
                  // Removing a kind that holds nothing loses nothing.
                  if (kind.name !== '' || kind.description !== '') {
                    changed()
                  }
                  remove(kind.id, index)
                }}
              />
            ))}
          </div>
          <Button ref={addButton} className={styles['startAction']} onClick={add}>
            Add a kind of change
          </Button>
        </>
      )}
    </SettingRow>
  )
}
