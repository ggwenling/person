import type { Snapshot } from '../../shared/meditation-contracts'

// Re-entering from a saved day clears the session. The snapshot then reports
// the engine default of 5 minutes, which was not the chosen duration.
export function knownSessionMinutes(snapshot: Snapshot): number | null {
  if (snapshot.status !== 'HOME' || snapshot.sessionId === null) return null
  if (!(snapshot.activeElapsedMs > 0) || snapshot.remainingMs > 0) return null
  return snapshot.durationMinutes
}
