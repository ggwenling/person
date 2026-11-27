export const DURATIONS = [5, 6, 7, 8, 9, 10] as const
export type DurationMinutes = (typeof DURATIONS)[number]
export type SessionStatus = 'LOCKED_IDLE' | 'DAILY_READY' | 'RUNNING' | 'PAUSED' | 'SAVE_PENDING' | 'COMPLETED' | 'HOME'
export type EnvironmentConstraint = 'minimized' | 'locked' | 'suspended' | 'reload'
export type PauseReason = EnvironmentConstraint | 'user' | 'confirmation' | 'clock-gap'

export interface Snapshot {
  readonly sessionId: string | null
  readonly revision: number
  readonly status: SessionStatus
  readonly durationMinutes: DurationMinutes
  readonly targetMs: number
  readonly activeElapsedMs: number
  readonly remainingMs: number
  readonly pauseReason: PauseReason | null
  readonly environmentConstraints: readonly EnvironmentConstraint[]
}

export type ErrorCode =
  | 'storage-unavailable'
  | 'save-failed'
  | 'meditation-required'
  | 'invalid-duration'
  | 'invalid-state'
  | 'environment-blocked'
  | 'invalid-request'
  | 'invalid-sender'
  | 'stale-session'

export type Result = { ok: true; snapshot: Snapshot } | { ok: false; code: ErrorCode; snapshot?: Snapshot }

export function secondsRemaining(remainingMs: number): number {
  return Math.ceil(remainingMs / 1000)
}


export interface MeditationApi {
  getSnapshot(): Promise<Result>
  start(input: { durationMinutes: DurationMinutes }): Promise<Result>
  pause(sessionId?: string, reason?: 'confirmation'): Promise<Result>
  resume(sessionId?: string): Promise<Result>
  cancel(sessionId?: string): Promise<Result>
  enterHome(sessionId?: string): Promise<Result>
  retrySave(): Promise<Result>
  quit(): Promise<Result>
  subscribeSnapshot(callback: (snapshot: Snapshot) => void): () => void
  subscribeReducedMotion(callback: (reduced: boolean) => void): () => void
}
