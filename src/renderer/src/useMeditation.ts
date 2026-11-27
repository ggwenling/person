import { meditation } from './meditation-api'
import { useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import type { ErrorCode, Result } from '../../shared/meditation-contracts'
import { acceptSnapshot } from './snapshots'
import type { Snapshot } from '../../shared/meditation-contracts'

const messages: Partial<Record<ErrorCode, string>> = {
  'save-failed': '仍无法保存记录，请检查本机存储空间和目录权限后重试。',
  'meditation-required': '今天还需完成一次冥想。',
  'invalid-duration': '请选择 5 到 10 分钟。',
  'invalid-state': '当前状态无法执行此操作。',
  'environment-blocked': '请恢复窗口并等待系统解锁后重试。',
  'stale-session': '会话已更新，请重试。',
}

async function withTimeout(request: () => Promise<Result>): Promise<Result> {
  let timeout: ReturnType<typeof setTimeout> | undefined
  try {
    return await Promise.race([
      request(),
      new Promise<never>((_resolve, reject) => {
        timeout = setTimeout(() => reject(new Error('Meditation IPC timed out')), 5_000)
      }),
    ])
  } finally {
    clearTimeout(timeout)
  }
}

export function useMeditation() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null)
  const [connection, setConnection] = useState<'loading' | 'ready' | 'error' | 'storage-error'>('loading')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const inFlight = useRef(false)

  const receive = useCallback((next: Snapshot) => {
    setSnapshot((current) => acceptSnapshot(current, next))
  }, [])

  const run = useCallback(async (action: () => Promise<Result>) => {
    if (inFlight.current) return null
    inFlight.current = true
    setBusy(true)
    setError('')
    try {
      const result = await withTimeout(action)
      if (result.ok) {
        // Commit the native reply before a view transition captures its destination.
        flushSync(() => {
          receive(result.snapshot)
          setConnection('ready')
        })
        return result.snapshot
      }
      if (result.snapshot) receive(result.snapshot)
      const message = messages[result.code]
      if (message) setError(message)
      else setConnection(result.code === 'storage-unavailable' ? 'storage-error' : 'error')
    } catch {
      setConnection('error')
    } finally {
      inFlight.current = false
      setBusy(false)
    }
    return null
  }, [receive])

  const connect = useCallback(() => run(() => meditation.getSnapshot()), [run])

  useEffect(() => {
    const unsubscribe = meditation.subscribeSnapshot(receive)
    void connect()
    return unsubscribe
  }, [connect, receive])

  return { snapshot, connection, error, busy, run, connect }
}
