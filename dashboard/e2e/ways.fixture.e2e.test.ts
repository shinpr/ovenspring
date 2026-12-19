// How you talk with the factory: Setup's Connect, Settings' Communication and the Now and issue lines
// that follow the chosen ways, in the production bundle against the fixture API (`serve`).
//
// Test skeleton (GH-140). Governing design: `docs/design/talk-with-the-factory-design.md`
// (Acceptance Criteria: Setup, Settings, Dashboard; Test Boundaries, Integration Verification
// Points "Setup save without Slack" and "Settings ways save, page"). UI Spec:
// `docs/ui-spec/oven-spring-ui-spec.md` WaysChoice, WaysRow, S-00 Connect and Set the goal,
// S-05 Connections, Decision status, S-02 IssueNow. PRD: `docs/prd/install-and-set-up-prd.md`
// AC-098, AC-099, AC-100; `docs/prd/dashboard-progress-prd.md` AC-049.
//
// Each test is added, with its imports, setup and assertions, in the earliest task where its
// boundary runs: after design step 4 (the dashboard), once `types.gen.ts` carries `ways`.
//
// Harness contract: real UI runtime (Playwright, production bundle, routing, `usePoll`,
// ShellContext); only the HTTP API is the fixture from `./support.ts`. The fixture follows the
// real contracts: `PUT /setup` takes `{cli, tracker, ways, slack|null, repo, github}` and its
// setup state carries the saved `ways`; `saveSettings` keeps the saved `ways`, Slack and notices
// of a `PUT /settings/communication` in the settings it answers; `refuse.communication` answers
// it with `400 {"errors": …}`; the overview fixture carries `ways`. Locate elements by role and
// name.
//
// Existing proof not duplicated here: `setup.fixture.e2e.test.ts` checks the Slack option before
// filling Slack's fields and expects `ways: ['slack']` in the `PUT /setup` body.
//
// Proof owned elsewhere: each wording state (golden states 18 to 23, every Decision status row,
// `ways: null`) by Storybook play tests and `lib/ways.ts` unit tests; the server's handling of
// the requests asserted here by the Rust unit tests in `crates/server/src/{setup,settings}.rs`.

import { expect, test } from '@playwright/test'
import { inReview } from '../src/fixtures/issue.ts'
import { request, working } from '../src/fixtures/overview.ts'
import { settings } from '../src/fixtures/settings.ts'
import { serve } from './support.ts'

// 1. Criteria: design AC Setup item 1 (dashboard side), Dashboard item 1 (SetupState.ways);
//    AC-098, AC-099; UI Spec S-00 Connect, Set the goal.
test('with only the session chosen, Connect saves no Slack and Set the goal says the proposal reaches the session', async ({
  page,
}) => {
  // Arrange
  const sent = await serve(page, { step: 'connect' })
  await page.goto('/setup')
  await expect(page.getByRole('heading', { level: 2 })).toHaveText('Connect')

  // Act
  await page.getByRole('checkbox', { name: 'Your coding agent session' }).check()
  await expect(
    page.getByText('Register Oven Spring’s MCP server and status line in your CLI.', {
      exact: false,
    })
  ).toBeVisible()
  await expect(page.getByLabel('Bot token', { exact: true })).toHaveCount(0)
  await expect(page.getByRole('textbox', { name: 'Channel ID' })).toHaveCount(0)
  await page.getByRole('radio', { name: 'Codex' }).check()
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(page.getByRole('heading', { level: 2 })).toHaveText('Run the product')
  await page.getByRole('button', { name: 'Continue' }).click()

  // Assert
  await expect(page.getByRole('heading', { level: 2 })).toHaveText('Set the goal')
  await expect(page.getByText(/^The goal says/)).toContainText(
    'the proposal reaches you in your coding agent session. Nothing is worked on until you approve it.'
  )
  const slackChecks = sent.filter(
    (r) =>
      r.path === '/setup/check' &&
      typeof r.body === 'object' &&
      r.body !== null &&
      'section' in r.body &&
      r.body.section === 'slack'
  )
  expect(slackChecks).toEqual([])
  expect(sent.find((r) => r.method === 'PUT' && r.path === '/setup')?.body).toEqual({
    cli: 'codex',
    tracker: { kind: 'github' },
    depth: 1,
    ways: ['session'],
    slack: null,
    repo: { baseBranch: 'main', mergeBy: 'factory' },
    github: { token: null },
  })
})

// 2. Criteria: design AC Settings item 1 and Dashboard item 3; AC-098, AC-100; UI Spec
//    Communication (Slack's part shown only while Slack is chosen). Error notices stays for every
//    choice: AC-078, AC-099, AC-102. Each per-way text is the `SettingsView` stories' proof.
test("the owner removes Slack from Settings; Slack's part goes and Error notices stays and saves", async ({
  page,
}) => {
  // Arrange: the settings fixture has Slack chosen.
  const sent = await serve(page, {
    saves: [
      { section: 'communication', config: { owner: { ways: ['session'] } } },
      { section: 'communication', config: { notices: { errors: false } } },
    ],
  })
  await page.goto('/settings/communication')
  const form = page.getByRole('form', { name: 'Communication' })
  await expect(form.getByRole('heading', { name: 'Slack' })).toBeVisible()

  // Act
  await form.getByRole('checkbox', { name: /^Slack/ }).uncheck()
  await form.getByRole('checkbox', { name: /Your coding agent session/ }).check()
  await form.getByRole('button', { name: 'Save changes' }).click()

  // Assert
  await expect(form.getByRole('status')).toHaveText('Saved.')
  await expect(form.getByRole('status')).toBeFocused()
  await expect(form.getByRole('heading', { name: 'Slack' })).toHaveCount(0)
  await expect(form.getByText('Slack is off. The connection and members stay saved.')).toBeVisible()
  const notices = form.getByRole('checkbox', { name: /Send error notices/ })
  await expect(notices).toBeChecked()
  await expect(notices).toHaveAccessibleDescription(
    /^Your coding agent session shows each error while it lasts\./
  )

  // Act: the session-only owner turns error notices off.
  await notices.uncheck()
  await form.getByRole('button', { name: 'Save changes' }).click()

  // Assert
  await expect(form.getByRole('status')).toHaveText('Saved.')
  expect(sent.filter((r) => r.method === 'PUT').map((r) => [r.path, r.body])).toEqual([
    ['/settings/communication', { ways: ['session'], slack: null, notices: { errors: true } }],
    ['/settings/communication', { ways: ['session'], slack: null, notices: { errors: false } }],
  ])
  await expect(notices).not.toBeChecked()
})

// 3. Criteria: design AC Settings item 3; AC-012, AC-060, AC-098; UI Spec Communication
//    "Slack off / returning", Credential "Reopen refused field with associated reason".
test('adding Slack back with a kept connection that the check refuses opens the refused token field with the reason', async ({
  page,
}) => {
  // Arrange: only the session chosen, with Slack's channel, members and tokens kept.
  const sent = await serve(page, {
    settings: { ...settings, config: { ...settings.config, owner: { ways: ['session'] } } },
    saves: [
      {
        section: 'communication',
        errors: { bot_token: 'Slack refused the bot token (invalid_auth).' },
      },
    ],
  })
  await page.goto('/settings/communication')
  const form = page.getByRole('form', { name: 'Communication' })

  // Act
  await form.getByRole('checkbox', { name: /^Slack/ }).check()
  await expect(
    form.getByText('Your saved connection and members will be checked again when you save.')
  ).toBeVisible()
  await expect(form.getByText(/Saved, ending in Q7mT\./)).toBeVisible()
  await expect(form.getByText(/Saved, ending in c2Vb\./)).toBeVisible()
  await form.getByRole('button', { name: 'Check and save' }).click()

  // Assert. An open token field is a password input, found by its role and name.
  const bot = form.getByRole('textbox', { name: 'Bot token' })
  await expect(bot).toBeVisible()
  await expect(bot).toHaveAttribute('type', 'password')
  await expect(bot).toHaveAccessibleDescription(/Slack refused the bot token \(invalid_auth\)\./)
  await expect(bot).toBeFocused()
  expect(sent.filter((r) => r.method === 'PUT').map((r) => [r.path, r.body])).toEqual([
    [
      '/settings/communication',
      {
        ways: ['slack', 'session'],
        slack: {
          place: 'channel',
          channel: 'C0123456789',
          owners: ['U0123456789'],
          botToken: null,
          appToken: null,
        },
        notices: { errors: true },
      },
    ],
  ])
  await expect(form.getByRole('checkbox', { name: /^Slack/ })).toBeChecked()
})

// 4. Criteria: design AC Dashboard item 1 (Overview.ways read on Now and the issue page); AC-029,
//    AC-049; UI Spec Decision status row "Coding agent session only | Message link recorded",
//    S-02 IssueNow "Waiting for you".
test('with only the session chosen, a decision asked in Slack before is answered in the session and still links its message', async ({
  page,
}) => {
  // Arrange: one merge approval on an issue, asked in Slack before Slack was removed.
  const message = 'https://acme.slack.test/archives/C01/p2'
  const decision = request('approve-merge', inReview.title, {
    issue: inReview.key,
    sprint: inReview.sprint,
    link: message,
    delivered: true,
  })
  await serve(page, {
    overview: { ...working, ways: ['session'], decisions: [decision] },
    issue: {
      ...inReview,
      now: { ...inReview.now, section: 'you', activity: null, next: null, since: null },
      decision,
    },
  })
  await page.goto('/')
  const row = page.getByRole('listitem', { name: new RegExp(`^${inReview.key} `) })

  // Act
  await expect(row).toContainText('Approve merge Review waits.Answer in your coding agent session')
  const nowMessage = row.getByRole('link', { name: /Slack message/ })
  await row.getByRole('link', { name: new RegExp(inReview.title) }).click()

  // Assert
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(inReview.outcome ?? '')
  const ask = page.getByText('Approve merge', { exact: true }).locator('../..')
  await expect(ask).toContainText('Answer in your coding agent session')
  await expect(ask.getByRole('link', { name: /Slack message/ })).toHaveAttribute('href', message)
  await expect(ask.getByRole('link', { name: /Slack message/ })).toHaveAttribute('target', '_blank')
  await expect(page.getByText(/Answer in Slack/)).toHaveCount(0)
  await page.goBack()
  await expect(row.getByRole('link', { name: /Approve merge/ })).toHaveCount(0)
  await expect(nowMessage).toHaveAttribute('href', message)
  await expect(nowMessage).toHaveAttribute('target', '_blank')
  await expect(page.getByText(/Answer in Slack/)).toHaveCount(0)
})
