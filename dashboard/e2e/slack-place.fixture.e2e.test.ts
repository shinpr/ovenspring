// Where in Slack the factory talks with the owner: Setup's Connect and Settings' Communication
// with a channel or a direct message, in the production bundle
// against the fixture API (`serve`).
//
// GH-146. Governing design: `docs/design/slack-direct-message-design.md`
// (Acceptance Criteria: Setup and Settings, Manifests and check item 5; Data Contracts
// POST /setup/check, PUT /setup, PUT settings section `slack` and the `slack` part of `ways`;
// UI Action - API Contract Mapping). UI Spec: `docs/ui-spec/oven-spring-ui-spec.md`
// SlackPlaceChoice, Setup (S-00) Connect, SlackRow, DmPerson, OwnersRow, WaysRow. PRDs:
// `docs/prd/install-and-set-up-prd.md` AC-060, AC-105, AC-106, AC-107;
// `docs/prd/owner-decisions-in-slack-prd.md` AC-109.
//
// Harness contract: real UI runtime (Playwright, production bundle, routing, the setup and
// settings fetches, `useChecks`); only the HTTP API is the fixture from `./support.ts`. The
// fixture follows the real contracts: `GET /setup` carries `slackManifests` and `slackPlace`;
// `POST /setup/check` for Slack takes `place` and `channel: null` and answers the ✓ line or
// `400 {errors}`; settings carry the saved `slack` with `place`; `refuse` answers the first save of
// a settings section with `400 {"errors": …}` under the Refusal key the test names. Each test
// asserts the requests in `sent`. Locate elements by role and name.
//
// Existing proof updated by the same task, not duplicated here: `setup.fixture.e2e.test.ts`
// expects `place: 'channel'` in the channel's `PUT /setup` `slack` body; `ways.fixture.e2e.test.ts`
// expects `place` in the `PUT /settings/communication` `slack` body when it adds Slack back.
//
// Proof owned elsewhere: each visual state of golden states 24 to 28 (SlackPlaceChoice, the
// how-to by place, the update block, the member's hint, the missing-field lists) and where each
// Refusal key renders in each form, by Storybook play tests (design,
// Integration Verification Points, Dashboard); the resume line by place (FactoryStatus, Run the
// product) by stories; the server's handling of each request by the Rust unit tests in
// `crates/server/src/{setup,settings}.rs`; `delivered`/`link` of a former place's wait by
// overview.rs and history.rs unit tests (the dashboard renders them as it does today).

import { expect, test } from '@playwright/test'
import type { Settings, SlackConfig, Way } from '../src/api/types.gen.ts'
import { settings } from '../src/fixtures/settings.ts'
import { type Sent, serve } from './support.ts'

const MEMBER = 'U0123456789'
const OTHER = 'U0222222222'
const UNKNOWN = 'U0333333333'

function withSlack(ways: Way[], slack: SlackConfig): Settings {
  return { ...settings, config: { ...settings.config, owner: { ways }, slack } }
}

const puts = (sent: Sent[]): unknown[][] =>
  sent.filter((r) => r.method === 'PUT').map((r) => [r.path, r.body])

// 1. Criteria: design AC Setup and Settings item 1, Manifests and check item 5 (Setup side);
//    AC-105, AC-106, AC-107; UI Spec Setup (S-00) Connect, SlackPlaceChoice.
test('with a direct message chosen, Connect checks and saves the place, one member and no channel', async ({
  page,
}) => {
  // Arrange
  const sent = await serve(page, { step: 'connect' })
  await page.goto('/setup')
  await page.getByRole('checkbox', { name: 'Slack' }).check()

  // Act
  await page
    .getByRole('group', { name: 'Where in Slack the factory talks with you' })
    .getByRole('radio', { name: 'In a direct message with the app' })
    .check()
  await expect(page.getByRole('textbox', { name: 'Channel ID' })).toHaveCount(0)
  await page.getByLabel('Bot token', { exact: true }).fill('xoxb-0001')
  await page.getByLabel('App-level token', { exact: true }).fill('xapp-0001')
  await page.getByRole('textbox', { name: 'Your Slack member ID' }).fill(MEMBER)

  // Assert: the check, sent with no channel, answers the direct message's line.
  await expect(
    page.getByText('Connected as Oven Spring. It talks with Mia Lindqvist in a direct message.')
  ).toBeVisible()
  expect(
    sent.filter((r) => r.path === '/setup/check').map((r) => [r.method, r.body])
  ).toContainEqual([
    'POST',
    {
      section: 'slack',
      botToken: 'xoxb-0001',
      appToken: 'xapp-0001',
      place: 'direct-message',
      channel: null,
      owner: MEMBER,
    },
  ])

  // Act
  await page.getByRole('radio', { name: 'Claude Code' }).check()
  await page.getByRole('button', { name: 'Continue' }).click()

  // Assert
  await expect(page.getByRole('heading', { level: 2 })).toHaveText('Run the product')
  const setup = puts(sent).find(([path]) => path === '/setup')
  expect(setup?.[1]).toMatchObject({
    ways: ['slack'],
    slack: {
      botToken: 'xoxb-0001',
      appToken: 'xapp-0001',
      place: 'direct-message',
      channel: null,
      owner: MEMBER,
    },
  })
})

// 2. Criteria: design AC Setup and Settings item 2, Manifests and check item 5 (Settings side);
//    AC-060, AC-105, AC-106, AC-107, AC-109; UI Spec Communication (Moving, Direct message).
test('moving Slack from a channel to a direct message keeps the draft on a refusal and saves the drafted place', async ({
  page,
}) => {
  // Arrange: a channel with two members; the first save refused for its member.
  const noMember = `Slack has no member ${UNKNOWN} (user_not_found).`
  const sent = await serve(page, {
    settings: withSlack(['slack'], {
      place: 'channel',
      channel: 'C0123456789',
      owners: [MEMBER, OTHER],
    }),
    saves: [
      { section: 'communication', errors: { 'slack.owners': noMember } },
      {
        section: 'communication',
        config: { slack: { place: 'direct-message', channel: 'C0123456789', owners: [MEMBER] } },
      },
    ],
  })
  await page.goto('/settings/communication')
  const form = page.getByRole('form', { name: 'Communication' })

  // Act
  await form.getByRole('radio', { name: 'In a direct message with the app' }).check()
  await expect(form.getByText('Update the Slack app first.')).toBeVisible()
  await expect(
    form.getByText(
      'What waits for you moves to the direct message, and nothing more is posted in the channel.'
    )
  ).toBeVisible()
  const person = form.getByRole('textbox', { name: 'Owner member ID' })
  await expect(person).toHaveAccessibleDescription(
    `Choose one member. Saving removes the other Slack owners (${MEMBER}, ${OTHER}).`
  )
  await person.fill(UNKNOWN)
  const bot = form.getByRole('textbox', { name: 'New bot token' })
  await bot.fill('xoxb-0003')
  await form.getByRole('button', { name: 'Check and save' }).click()

  // Assert: the refusal under the member, the draft kept, nothing saved.
  await expect(person).toHaveAccessibleDescription(
    /Slack has no member U0333333333 \(user_not_found\)\./
  )
  await expect(person).toBeFocused()
  await expect(person).toHaveValue(UNKNOWN)
  await expect(bot).toHaveValue('xoxb-0003')

  // Act
  await person.fill(MEMBER)
  await form.getByRole('button', { name: 'Check and save' }).click()

  // Assert
  await expect(form.getByRole('status')).toHaveText('Saved.')
  // The refused save sent the drafted place with the entered member; the retry, the corrected one.
  const drafted = (owner: string) => [
    '/settings/communication',
    {
      ways: ['slack'],
      slack: {
        place: 'direct-message',
        channel: 'C0123456789',
        owners: [owner],
        botToken: 'xoxb-0003',
        appToken: null,
      },
      notices: { errors: true },
    },
  ]
  expect(puts(sent)).toEqual([drafted(UNKNOWN), drafted(MEMBER)])
  await expect(form.getByRole('radio', { name: 'In a direct message with the app' })).toBeChecked()
  await expect(form.getByText('Connected when last saved.')).toBeVisible()
  await expect(person).toHaveValue(MEMBER)
})

// 3. Criteria: design UI Action - API Contract Mapping, Save (Communication, a direct message);
//    AC-106, AC-109; UI Spec Communication (Direct message).
test('with a direct message saved, another member is saved in the same place', async ({ page }) => {
  // Arrange
  const sent = await serve(page, {
    saves: [
      {
        section: 'communication',
        config: { slack: { place: 'direct-message', channel: 'C0123456789', owners: [OTHER] } },
      },
    ],
    // A direct message reached from a channel keeps that channel's ID for a switch back.
    settings: withSlack(['slack'], {
      place: 'direct-message',
      channel: 'C0123456789',
      owners: [MEMBER],
    }),
  })
  await page.goto('/settings/communication')
  const form = page.getByRole('form', { name: 'Communication' })

  // Act
  await form.getByRole('textbox', { name: 'Owner member ID' }).fill(OTHER)
  await form.getByRole('button', { name: 'Check and save' }).click()

  // Assert
  await expect(form.getByRole('status')).toHaveText('Saved.')
  expect(puts(sent)).toEqual([
    [
      '/settings/communication',
      {
        ways: ['slack'],
        slack: {
          place: 'direct-message',
          channel: 'C0123456789',
          owners: [OTHER],
          botToken: null,
          appToken: null,
        },
        notices: { errors: true },
      },
    ],
  ])
  await expect(form.getByRole('textbox', { name: 'Owner member ID' })).toHaveValue(OTHER)
})

// 4. Criteria: design UI Action - API Contract Mapping, Save (Communication adding Slack back);
//    AC-105, AC-106; UI Spec Communication (Slack off / returning, Direct message).
test('adding Slack back with a kept direct message saves it with its place and member', async ({
  page,
}) => {
  // Arrange: only the session chosen, with a direct message kept.
  const sent = await serve(page, {
    saves: [{ section: 'communication', config: { owner: { ways: ['slack', 'session'] } } }],
    settings: withSlack(['session'], {
      place: 'direct-message',
      channel: null,
      owners: [MEMBER],
    }),
  })
  await page.goto('/settings/communication')
  const form = page.getByRole('form', { name: 'Communication' })

  // Act
  await form.getByRole('checkbox', { name: /^Slack/ }).check()
  await expect(form.getByRole('radio', { name: 'In a direct message with the app' })).toBeChecked()
  await expect(form.getByRole('textbox', { name: 'Owner member ID' })).toHaveValue(MEMBER)
  await expect(form.getByRole('textbox', { name: 'Channel ID' })).toHaveCount(0)
  await form.getByRole('button', { name: 'Check and save' }).click()

  // Assert
  await expect(form.getByRole('status')).toHaveText('Saved.')
  expect(puts(sent)).toEqual([
    [
      '/settings/communication',
      {
        ways: ['slack', 'session'],
        slack: {
          place: 'direct-message',
          channel: null,
          owners: [MEMBER],
          botToken: null,
          appToken: null,
        },
        notices: { errors: true },
      },
    ],
  ])
  await expect(form.getByText('Connected when last saved.')).toBeVisible()
})
