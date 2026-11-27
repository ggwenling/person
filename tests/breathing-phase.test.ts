import { describe, expect, it } from 'vitest'
import { breathingFrame } from '../src/renderer/src/breathing'
import { acceptSnapshot } from '../src/renderer/src/snapshots'
import { secondsRemaining, type Snapshot } from '../src/shared/meditation-contracts'

describe('renderer snapshot and breathing presentation', () => {
  it('expands for 4s, holds for 4s and contracts for 6s without a scale jump', () => {
    expect(breathingFrame(0).phase).toBe('吸气')
    expect(breathingFrame(3_999).phase).toBe('吸气')
    expect(breathingFrame(4_000).phase).toBe('停留')
    expect(breathingFrame(7_999)).toEqual(breathingFrame(4_000))
    expect(breathingFrame(8_000).phase).toBe('呼气')
    expect(breathingFrame(8_000).scale).toBe(breathingFrame(4_000).scale)
    expect(breathingFrame(13_999).phase).toBe('呼气')
    expect(breathingFrame(14_000)).toEqual(breathingFrame(0))
    expect(breathingFrame(3_999).scale).toBeCloseTo(breathingFrame(4_000).scale, 6)
    expect(breathingFrame(13_999).scale).toBeCloseTo(breathingFrame(14_000).scale, 6)
    expect(breathingFrame(4_000).scale).toBeGreaterThan(breathingFrame(0).scale)
  })

  it('does not display zero while there is active time remaining', () => {
    expect(secondsRemaining(1)).toBe(1)
    expect(secondsRemaining(0.001)).toBe(1)
    expect(secondsRemaining(0)).toBe(0)
  })

  it('ignores old revisions from the same or an earlier session', () => {
    const idle: Snapshot = {
      sessionId: null, revision: 0, status: 'LOCKED_IDLE', durationMinutes: 5,
      targetMs: 300_000, activeElapsedMs: 0, remainingMs: 300_000, pauseReason: null, environmentConstraints: [],
    }
    const first = { ...idle, sessionId: 'first', revision: 1, status: 'RUNNING' } satisfies Snapshot
    const firstTick = { ...first, revision: 2, activeElapsedMs: 250, remainingMs: 299_750 }
    const second = { ...first, sessionId: 'second', revision: 5, durationMinutes: 10, targetMs: 600_000, remainingMs: 600_000 } satisfies Snapshot
    expect(acceptSnapshot(null, idle)).toBe(idle)
    expect(acceptSnapshot(firstTick, first)).toBe(firstTick)
    expect(acceptSnapshot(firstTick, second)).toBe(second)
    expect(acceptSnapshot(second, firstTick)).toBe(second)
    expect(acceptSnapshot(second, second)).toBe(second)
  })
})

