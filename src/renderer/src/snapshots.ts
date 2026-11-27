import type { Snapshot } from '../../shared/meditation-contracts'

// Revisions are monotonic across all sessions in the same main process.
export function acceptSnapshot(current: Snapshot | null, incoming: Snapshot): Snapshot {
  return current !== null && current.revision >= incoming.revision ? current : incoming
}
