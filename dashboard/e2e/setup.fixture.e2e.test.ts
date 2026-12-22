import { expect, test } from '@playwright/test'
import { serve } from './support.ts'

test('a first start goes through Connect, with the sub-issue depth chosen, Run the product and Set the goal to Now', async ({
  page,
}) => {
  const sent = await serve(page, { step: 'connect' })
  await page.goto('/settings')
  await expect(page).toHaveURL(/\/setup$/)
  await expect(page.getByRole('heading', { level: 2 })).toHaveText('Connect')

  await page.getByRole('checkbox', { name: 'Slack' }).check()
  await page.getByLabel('Bot token', { exact: true }).fill('xoxb-0001')
  await page.getByLabel('App-level token', { exact: true }).fill('xapp-0001')
  await page.getByRole('textbox', { name: 'Channel ID' }).fill('C0123456789')
  await page.getByRole('textbox', { name: 'Your Slack member ID' }).fill('U0123456789')
  await page.getByRole('radio', { name: 'Codex' }).check()
  await page.getByRole('textbox', { name: 'Sub-issue depth' }).fill('2')
  await expect(page.locator('#setup-ways').getByText('Connected.')).toBeVisible()
  await page.getByRole('button', { name: 'Continue' }).click()

  await expect(page.getByRole('heading', { level: 2 })).toHaveText('Run the product')
  await expect(page.getByText(/Started on port 4101/)).toBeVisible()
  const ports = page.getByRole('textbox', { name: 'Ports per issue' })
  await expect(ports).toHaveValue('2')
  await ports.fill('3')
  await page.getByRole('button', { name: 'Continue' }).click()

  await expect(page.getByRole('heading', { level: 2 })).toHaveText('Set the goal')
  await expect(page.getByText(/^The goal says/)).toContainText(
    'the proposal reaches you in Slack. Nothing is worked on until you approve it.'
  )
  await page.getByRole('textbox', { name: 'Goal' }).fill('Shoppers find the right product.')
  await page.getByRole('button', { name: 'Start' }).click()

  await expect(page).toHaveURL(/\/$/)
  await expect(page.getByRole('region', { name: 'Product goal' })).toContainText(
    'Shoppers find the right product.'
  )
  const saves = sent.filter((r) => r.method === 'PUT').map((r) => [r.path, r.body])
  expect(saves).toEqual([
    [
      '/setup',
      {
        cli: 'codex',
        tracker: { kind: 'github' },
        depth: 2,
        ways: ['slack'],
        slack: {
          botToken: 'xoxb-0001',
          appToken: 'xapp-0001',
          place: 'channel',
          channel: 'C0123456789',
          owner: 'U0123456789',
        },
        repo: { baseBranch: 'main', mergeBy: 'factory' },
        github: { token: null },
      },
    ],
    [
      '/setup/run',
      {
        runs: 'commands',
        setup: 'pnpm install --frozen-lockfile',
        start: 'pnpm dev --port $PORT',
        ready: 'http://localhost:$PORT/health',
        port_count: 3,
      },
    ],
    ['/goal', { text: 'Shoppers find the right product.' }],
  ])
})
