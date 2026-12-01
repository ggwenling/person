import { describe, expect, it } from 'vitest'
import type { Snapshot } from '../src/shared/meditation-contracts'
import { knownSessionMinutes } from '../src/renderer/src/workbench-state'

function snapshot(partial: Partial<Snapshot>): Snapshot {
  return {
    sessionId: null,
    revision: 1,
    status: 'HOME',
    durationMinutes: 5,
    targetMs: 300_000,
    activeElapsedMs: 0,
    remainingMs: 300_000,
    pauseReason: null,
    environmentConstraints: [],
    ...partial,
  }
}

describe('knownSessionMinutes', () => {
  it('shows the minutes of a session completed in this process', () => {
    expect(knownSessionMinutes(snapshot({
      sessionId: 'session-1',
      durationMinutes: 8,
      targetMs: 480_000,
      activeElapsedMs: 480_000,
      remainingMs: 0,
    }))).toBe(8)
  })

  it('keeps a real 5 minute session distinct from the engine default', () => {
    expect(knownSessionMinutes(snapshot({
      sessionId: 'session-1',
      durationMinutes: 5,
      targetMs: 300_000,
      activeElapsedMs: 300_000,
      remainingMs: 0,
    }))).toBe(5)
  })

  it('hides the default 5 minutes when today was reopened without a session', () => {
    expect(knownSessionMinutes(snapshot({
      sessionId: null,
      durationMinutes: 5,
      activeElapsedMs: 0,
      remainingMs: 300_000,
    }))).toBeNull()
  })

  it('hides a duration that is still counting or belongs to another screen', () => {
    expect(knownSessionMinutes(snapshot({
      sessionId: 'session-1',
      durationMinutes: 10,
      targetMs: 600_000,
      activeElapsedMs: 120_000,
      remainingMs: 480_000,
    }))).toBeNull()
    expect(knownSessionMinutes(snapshot({
      status: 'COMPLETED',
      sessionId: 'session-1',
      durationMinutes: 6,
      targetMs: 360_000,
      activeElapsedMs: 360_000,
      remainingMs: 0,
    }))).toBeNull()
  })
})
