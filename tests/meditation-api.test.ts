import { afterEach, describe, expect, it, vi } from 'vitest'
import { meditation } from '../src/renderer/src/meditation-api'

const { invoke, listen } = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen }))

afterEach(() => {
  invoke.mockReset()
  listen.mockReset()
})

describe('Tauri renderer subscriptions', () => {
  it('removes a native listener registered after its component has already unmounted', async () => {
    const nativeStop = vi.fn()
    let register!: (stop: () => void) => void
    listen.mockReturnValue(new Promise((resolve) => { register = resolve }))

    const receive = vi.fn()
    const cleanup = meditation.subscribeSnapshot(receive)
    cleanup()
    register(nativeStop)
    await vi.waitFor(() => expect(nativeStop).toHaveBeenCalledOnce())
    expect(receive).not.toHaveBeenCalled()
    expect(invoke).not.toHaveBeenCalled()
  })

  it('delivers newer motion events without replacing them with an older initial reply', async () => {
    const nativeStop = vi.fn()
    let initialReply!: (reduced: boolean) => void
    invoke.mockReturnValue(new Promise((resolve) => { initialReply = resolve }))
    listen.mockResolvedValue(nativeStop)

    const receive = vi.fn()
    const cleanup = meditation.subscribeReducedMotion(receive)
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('meditation_reduced_motion'))
    const relay = listen.mock.calls[0]?.[1]
    relay({ payload: true })
    initialReply(false)
    await Promise.resolve()
    expect(receive.mock.calls).toEqual([[true]])

    cleanup()
    relay({ payload: false })
    expect(receive.mock.calls).toEqual([[true]])
    expect(nativeStop).toHaveBeenCalledOnce()
  })
})

