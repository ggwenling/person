const INHALE_MS = 4_000
const EXHALE_START_MS = 8_000
const CYCLE_MS = 14_000

export function breathingFrame(activeElapsedMs: number) {
  const ms = activeElapsedMs % CYCLE_MS
  const phase = ms < INHALE_MS ? '吸气' : ms < EXHALE_START_MS ? '停留' : '呼气'
  const expansion = phase === '吸气' ? ms / INHALE_MS
    : phase === '停留' ? 1 : (CYCLE_MS - ms) / (CYCLE_MS - EXHALE_START_MS)
  const eased = expansion * expansion * (3 - 2 * expansion)
  return { phase, scale: 0.96 + 0.07 * eased }
}
