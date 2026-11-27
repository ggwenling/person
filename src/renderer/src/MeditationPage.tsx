import { useLayoutEffect, useRef, useState } from 'react'
import { Pause, Play, RotateCcw, Square } from 'lucide-react'
import { secondsRemaining, type Result, type Snapshot } from '../../shared/meditation-contracts'
import { BreathingOrb } from './BreathingOrb'
import { breathingFrame } from './breathing'
import { meditation } from './meditation-api'

interface Props {
  snapshot: Snapshot
  busy: boolean
  onEnd: () => void
  run: (action: () => Promise<Result>) => Promise<Snapshot | null>
}

export function MeditationPage({ snapshot, busy, run, onEnd }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [confirmation, setConfirmation] = useState<'end' | 'reset' | null>(null)
  const running = snapshot.status === 'RUNNING'
  const seconds = secondsRemaining(snapshot.remainingMs)
  const time = [Math.floor(seconds / 60), seconds % 60].map(n => String(n).padStart(2, '0')).join(':')
  const phase = breathingFrame(snapshot.activeElapsedMs).phase
  const sessionId = snapshot.sessionId ?? undefined
  useLayoutEffect(() => { if (confirmation) dialog.current?.showModal() }, [confirmation])

  async function confirm(action: 'end' | 'reset') {
    const result = await run(() => meditation.pause(sessionId, 'confirmation'))
    if (result?.status === 'PAUSED') setConfirmation(action)
  }
  function finishConfirmation(event: React.SyntheticEvent<HTMLDialogElement>) {
    const confirmed = event.currentTarget.returnValue === 'confirm'
    event.currentTarget.returnValue = ''
    setConfirmation(null)
    if (!confirmed) return
    if (confirmation === 'end') {
      onEnd()
      return
    }
    if (confirmation === 'reset') void run(async () => {
      const ended = await meditation.cancel(sessionId)
      return ended.ok ? meditation.start({ durationMinutes: snapshot.durationMinutes }) : ended
    })
  }
  return <section className="practice" aria-label="呼吸引导">
    <div className="dial">
      <BreathingOrb elapsedMs={snapshot.activeElapsedMs} running={running} />
      <div className="dial-content">
        <p className="dial-label">跟随呼吸</p>
        <p className="time" role="timer" aria-label={`剩余 ${Math.floor(seconds / 60)} 分 ${seconds % 60} 秒`}>{time}</p>
        <p className="rhythm">吸气 4 秒 · 停留 4 秒 · 呼气 6 秒</p>
        <svg className="breath-wave" viewBox="0 0 220 46" aria-hidden="true">
          <defs><linearGradient id="wave"><stop stopColor="#bda789" stopOpacity="0"/><stop offset=".5" stopColor="#fff1da"/><stop offset="1" stopColor="#bda789" stopOpacity="0"/></linearGradient></defs>
          <path d="M0 40 C60 41 67 38 86 21 Q110 -3 134 21 C153 38 160 41 220 40" fill="none" stroke="url(#wave)" strokeWidth="3"/>
        </svg>
        <p className="phase" role="status">{running ? (phase === '停留' ? '轻轻停留…' : `正在${phase}…`) : '已暂停'}</p>
        <progress aria-label="冥想进度" title={`已完成 ${Math.floor(100 * snapshot.activeElapsedMs / snapshot.targetMs)}%`} value={snapshot.activeElapsedMs} max={snapshot.targetMs}/>
      </div>
    </div>
    <div className="session-actions">
      <button className="primary" disabled={busy || (!running && snapshot.environmentConstraints.length > 0)}
        onClick={() => void run(() => running ? meditation.pause(sessionId) : meditation.resume(sessionId))}>
        {running ? <Pause/> : <Play/>}{running ? '暂停' : '继续冥想'}
      </button>
      <button className="secondary" disabled={busy} onClick={() => void confirm('end')}><Square/>结束冥想</button>
    </div>
    <button className="reset" disabled={busy} onClick={() => void confirm('reset')}><RotateCcw/>重置</button>
    {!running && snapshot.pauseReason === 'clock-gap' && <p className="pause-note">计时已暂停，点击继续。</p>}
    <dialog ref={dialog} aria-labelledby="end-title" aria-describedby="end-description" onClose={finishConfirmation}>
      <h2 id="end-title">{confirmation === 'reset' ? '重新开始冥想？' : '结束本次冥想？'}</h2>
      <p id="end-description">{confirmation === 'reset' ? `将清空本次进度，重新开始 ${snapshot.durationMinutes} 分钟冥想。` : '本次进度将清空，尚未解锁工作台。'}</p>
      <form method="dialog" className="dialog-actions">
        <button className="primary" value="return">返回冥想</button>
        <button className="secondary" value="confirm">{confirmation === 'reset' ? '重新开始' : '结束并返回'}</button>
      </form>
    </dialog>
  </section>
}
