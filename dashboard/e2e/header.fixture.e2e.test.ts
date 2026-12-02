import { expect, test } from '@playwright/test'
import { serve } from './support.ts'

test('a newer release is offered in the header with how to install it', async ({ page }) => {
  await serve(page, {
    version: { running: '0.1.0', update: { kind: 'available', version: '0.2.0' } },
  })
  await page.goto('/activity')

  const header = page.getByRole('banner')
  await expect(header.getByText('v0.1.0', { exact: true })).toBeVisible()
  const offer = header.getByRole('button', { name: 'v0.2.0 is out' })
  await offer.click()

  await expect(offer).toHaveAttribute('aria-expanded', 'true')
  await expect(header.getByText('Oven Spring 0.2.0 is out.')).toBeVisible()
  await expect(header.getByRole('link', { name: /What's new/ })).toHaveAttribute(
    'href',
    'https://github.com/shinpr/ovenspring/releases/tag/v0.2.0'
  )
  await expect(header.locator('code')).toHaveText(
    'curl -fsSL https://github.com/shinpr/ovenspring/releases/latest/download/install.sh | sh'
  )
  await expect(header.getByText(/in the folder of each repository/)).toBeVisible()
})

test('an installed version that is not running yet asks for a restart', async ({ page }) => {
  await serve(page, {
    version: { running: '0.1.0', update: { kind: 'restart', version: '0.2.0' } },
  })
  await page.goto('/')

  const header = page.getByRole('banner')
  await header.getByRole('button', { name: 'Restart to run v0.2.0' }).click()

  await expect(
    header.getByText('Oven Spring 0.2.0 is installed, but this repository still runs 0.1.0.')
  ).toBeVisible()
  await expect(header.getByText(/in this repository's folder/)).toBeVisible()
  await expect(header.locator('code')).toHaveCount(0)
})
