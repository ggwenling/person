import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { MeditationApi, Result, Snapshot } from '../../shared/meditation-contracts'

const request = (action: string, args?: object): Promise<Result> =>
  invoke('meditation_request', { payload: { action, ...args } })

function subscribe<T>(event: string, initial: () => Promise<T>, receive: (value: T) => void): () => void {
  let disposed = false
  let unlisten: (() => void) | undefined
  let receivedUpdate = false

  void listen<T>(event, ({ payload }) => {
    receivedUpdate = true
    if (!disposed) receive(payload)
  }).then(async (stop) => {
    if (disposed) {
      stop()
      return
    }
    unlisten = stop
    receivedUpdate = false
    const value = await initial()
    if (!disposed && !receivedUpdate) receive(value)
  }).catch(() => {})

  return () => {
    disposed = true
    unlisten?.()
  }
}

export const meditation: MeditationApi = {
  getSnapshot: () => request('getSnapshot'),
  start: ({ durationMinutes }) => request('start', { durationMinutes }),
  pause: (sessionId, reason) => request('pause', { sessionId, reason }),
  resume: (sessionId) => request('resume', { sessionId }),
  cancel: (sessionId) => request('cancel', { sessionId }),
  enterHome: (sessionId) => request('enterHome', { sessionId }),
  retrySave: () => request('retrySave'),
  quit: () => request('quit'),
  subscribeSnapshot: (callback) => subscribe<Snapshot>('meditation-snapshot', async () => {
    const result = await request('getSnapshot')
    if (!result.ok) throw new Error(result.code)
    return result.snapshot
  }, callback),
  subscribeReducedMotion: (callback) => subscribe(
    'meditation-reduced-motion', () => invoke<boolean>('meditation_reduced_motion'), callback,
  ),
}
