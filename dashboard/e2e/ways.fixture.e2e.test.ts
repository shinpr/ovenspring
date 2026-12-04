// How you talk with the factory: Setup's Connect, Settings' WaysRow and the Now and issue lines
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
// setup state carries the saved `ways`; `saveSettings` keeps the saved `ways` in the settings it
// answers (as it keeps notices); `refuse.ways` answers `PUT /settings/ways` with
// `400 {"errors": …}`; the overview fixture carries `ways`. Locate elements by role and name.
//
// Existing proof updated by the same task, not duplicated here: `setup.fixture.e2e.test.ts`
// checks the Slack option before filling Slack's fields and expects `ways: ['slack']` in the
// `PUT /setup` body; `events.fixture.e2e.test.ts`'s Connections row-order assertion becomes the
// new rows ("Change GitHub", "Change Issue tracker", "Change How you talk with the factory",
// "Change Slack", "Change Error notices", "Change Who the factory answers").
//
// Proof owned elsewhere: each wording state (golden states 18 to 23, every Decision status row,
// `ways: null`) by Storybook play tests and `lib/ways.ts` unit tests; the server's handling of
// the requests asserted here by the Rust unit tests in `crates/server/src/{setup,settings}.rs`.

import { expect, test } from '@playwright/test'
import { inReview } from '../src/fixtures/issue.ts'
import { working } from '../src/fixtures/overview.ts'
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

// 2. Criteria: design AC Settings item 1 and Dashboard item 3; AC-098, AC-100; UI Spec WaysRow,
//    S-05 Connections (Slack's row shown only while Slack is chosen). Error notices stays for every
//    choice: `docs/design/session-errors-and-pause-design.md` AC "Error notices in Settings";
//    AC-078, AC-099, AC-102. Each per-way text is the `SettingsView` stories' proof.
test("the owner removes Slack from Settings; Slack's row goes and Error notices stays and saves", async ({
  page,
}) => {
  // Arrange: the settings fixture has Slack chosen.
  const sent = await serve(page)
  await page.goto('/settings/connections')
  await expect(page.getByRole('button', { name: 'Change Slack' })).toBeVisible()

  // Act
  await page.getByRole('button', { name: 'Change How you talk with the factory' }).click()
  await page.getByRole('checkbox', { name: 'Slack' }).uncheck()
  await page.getByRole('checkbox', { name: 'Your coding agent session' }).check()
  await page.getByRole('button', { name: 'Save', exact: true }).click()

  // Assert
  const change = page.getByRole('button', { name: 'Change How you talk with the factory' })
  await expect(change).toBeFocused()
  expect(sent.filter((r) => r.method === 'PUT').map((r) => [r.path, r.body])).toEqual([
    ['/settings/ways', { ways: ['session'], slack: null }],
  ])
  await expect(
    page
      .getByRole('listitem')
      .filter({ has: change })
      .getByText('Your coding agent session', { exact: true })
  ).toBeVisible()
  await expect(page.getByRole('button', { name: 'Change Slack' })).toHaveCount(0)
  const notices = page.getByRole('button', { name: 'Change Error notices' })
  await expect(notices).toBeVisible()
  const rows = await page.getByRole('listitem').allTextContents()
  const at = (name: string): number => rows.findIndex((row) => row.startsWith(name))
  expect(at('Error notices')).toBe(at('How you talk with the factory') + 1)
  expect(at('Who the factory answers')).toBe(at('Error notices') + 1)
  const noticesRow = page.getByRole('listitem').filter({ has: notices })
  await expect(noticesRow.getByText('On', { exact: true })).toBeVisible()
  await expect(noticesRow.getByText('Off', { exact: true })).toHaveCount(0)

  // Act: the session-only owner turns error notices off.
  await notices.click()
  await page
    .getByRole('form', { name: 'Error notices' })
    .getByRole('radio', { name: 'Off' })
    .check()
  await page.getByRole('button', { name: 'Save', exact: true }).click()

  // Assert
  await expect(notices).toBeFocused()
  expect(sent.filter((r) => r.method === 'PUT').map((r) => [r.path, r.body])).toEqual([
    ['/settings/ways', { ways: ['session'], slack: null }],
    ['/settings/notices', { errors: false }],
  ])
  await expect(noticesRow.getByText('Off', { exact: true })).toBeVisible()
  await expect(
    noticesRow.getByText('Your coding agent session shows each error while it lasts.')
  ).toBeVisible()
  await expect(noticesRow).not.toContainText('Slack')
})

// 3. Criteria: design AC Settings item 3; AC-012, AC-060, AC-098; UI Spec WaysRow "Refused by the
//    check or the server", Visual Acceptance 21.
test('adding Slack back with a kept connection that the check refuses opens the refused token field with the reason', async ({
  page,
}) => {
  // Arrange: only the session chosen, with Slack's channel, members and tokens kept.
  const sent = await serve(page, {
    settings: { ...settings, config: { ...settings.config, owner: { ways: ['session'] } } },
    refuse: { ways: { bot_token: 'Slack refused the bot token (invalid_auth).' } },
  })
  await page.goto('/settings/connections')

  // Act
  await page.getByRole('button', { name: 'Change How you talk with the factory' }).click()
  await page.getByRole('checkbox', { name: 'Slack' }).check()
  const form = page.getByRole('form', { name: 'How you talk with the factory' })
  await expect(
    form.getByText(
      'The Slack connection you used before is kept, with its members. It is checked again when you save.'
    )
  ).toBeVisible()
  await expect(form.getByText(/Saved, ending in Q7mT\./)).toBeVisible()
  await expect(form.getByText(/Saved, ending in c2Vb\./)).toBeVisible()
  await form.getByRole('button', { name: 'Check and save' }).click()

  // Assert. An open token field is a password input, which has no textbox role, so it is found
  // by its label.
  const bot = form.getByLabel('Bot token', { exact: true })
  await expect(bot).toBeVisible()
  await expect(bot).toHaveJSProperty('tagName', 'INPUT')
  await expect(bot).toHaveAccessibleDescription(/Slack refused the bot token \(invalid_auth\)\./)
  await expect(bot).toBeFocused()
  expect(sent.filter((r) => r.method === 'PUT').map((r) => [r.path, r.body])).toEqual([
    [
      '/settings/ways',
      {
        ways: ['slack', 'session'],
        slack: { channel: 'C0123456789', owners: ['U0123456789'], botToken: null, appToken: null },
      },
    ],
  ])
  await expect(form).toBeVisible()
  await expect(form.getByRole('checkbox', { name: 'Slack' })).toBeChecked()
})

// 4. Criteria: design AC Dashboard item 1 (Overview.ways read on Now and the issue page); AC-029,
//    AC-049; UI Spec Decision status row "Coding agent session only | Message link recorded",
//    S-02 IssueNow "Waiting for you".
test('with only the session chosen, a decision asked in Slack before is answered in the session and still links its message', async ({
  page,
}) => {
  // Arrange: one merge approval on an issue, asked in Slack before Slack was removed.
  const message = 'https://acme.slack.test/archives/C01/p2'
  const decision = {
    issue: inReview.key,
    ask: 'approve-merge' as const,
    title: inReview.title,
    link: message,
    delivered: true,
  }
  await serve(page, {
    overview: { ...working, ways: ['session'], decisions: [decision] },
    issue: {
      ...inReview,
      now: { ...inReview.now, section: 'you', activity: null, next: null, since: null },
      decision,
    },
  })
  await page.goto('/')
  const yours = page.getByRole('region', { name: 'Waiting for you' })
  const row = yours.getByRole('listitem').filter({ hasText: inReview.title })

  // Act
  await expect(row).toContainText('Approve merge · in your coding agent session · Slack message')
  const nowMessage = row.getByRole('link', { name: /Slack message/ })
  await row.getByRole('link', { name: inReview.title }).click()

  // Assert
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(inReview.title)
  const line = page.getByText(/^Waiting for you: Approve merge/).locator('..')
  await expect(line).toContainText('Answer in your coding agent session.')
  await expect(line.getByRole('link', { name: /Slack message/ })).toHaveAttribute('href', message)
  await expect(line.getByRole('link', { name: /Slack message/ })).toHaveAttribute(
    'target',
    '_blank'
  )
  await expect(page.getByText(/Answer in Slack/)).toHaveCount(0)
  await page.goBack()
  await expect(row.getByRole('link', { name: /Approve merge/ })).toHaveCount(0)
  await expect(nowMessage).toHaveAttribute('href', message)
  await expect(nowMessage).toHaveAttribute('target', '_blank')
  await expect(page.getByText(/Answer in Slack/)).toHaveCount(0)
})
