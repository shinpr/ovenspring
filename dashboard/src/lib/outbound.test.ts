import { describe, expect, it } from 'vitest'
import { outbound } from './outbound.ts'

describe('outbound', () => {
  it('keeps HTTP(S) destinations as they are', () => {
    expect(outbound('https://github.com/acme/storefront/pull/9')).toBe(
      'https://github.com/acme/storefront/pull/9'
    )
    expect(outbound('http://localhost:4100/')).toBe('http://localhost:4100/')
  })

  it("resolves a path against the dashboard's own address", () => {
    expect(outbound('/api/v1/launches/r-301/log', 'http://127.0.0.1:4173/runs/r-301')).toBe(
      '/api/v1/launches/r-301/log'
    )
    expect(outbound('javascript:alert(1)', 'http://127.0.0.1:4173/')).toBeNull()
  })

  it('refuses other schemes, and paths and text without a base', () => {
    expect(outbound('javascript:alert(1)')).toBeNull()
    expect(outbound('mailto:owner@example.com')).toBeNull()
    expect(outbound('slack://channel?id=C1')).toBeNull()
    expect(outbound('file:///etc/passwd')).toBeNull()
    expect(outbound('/issues/GH-204')).toBeNull()
    expect(outbound('not a link')).toBeNull()
  })
})
