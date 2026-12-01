import { useEffect, useRef, useState } from 'react'
import { ArrowLeft, Brain, Flower2, Moon, Play, Waves } from 'lucide-react'
import { DURATIONS, type DurationMinutes, type Result } from '../../shared/meditation-contracts'
import portrait from './assets/meditation-portrait.webp'
import sessionPortrait from './assets/meditation-session.webp'
import { BreathingOrb } from './BreathingOrb'
import { MeditationPage } from './MeditationPage'
import { meditation } from './meditation-api'
import { useMeditation } from './useMeditation'
import { WelcomePage } from './WelcomePage'
import { Workbench } from './Workbench'

const benefits = [
  { icon: Brain, title: '提升专注', text: '让思绪更清晰' },
  { icon: Waves, title: '缓解压力', text: '释放紧张与焦虑' },
  { icon: Moon, title: '改善睡眠', text: '为入睡留一刻宁静' },
  { icon: Flower2, title: '稳定情绪', text: '以更平和的心态面对挑战' },
]

function Intro({ compact = false }: { compact?: boolean }) {
  return <header className={compact ? 'intro intro--compact' : 'intro'}>
    <p className="eyebrow" lang="en">Mindfulness Meditation</p>
    <h1 tabIndex={-1}>在专注中沉静，<br/>让内心更强大</h1>
    <p className="intro-copy">通过{compact ? '冥想' : '短时冥想'}，放松身心、提升专注、稳定情绪。
      {!compact && <><br/>在日常中找回内在的平衡与力量。</>}</p>
  </header>
}

export function App() {
  const { snapshot, connection, error, busy, run, connect } = useMeditation()
  const [duration, setDuration] = useState<DurationMinutes>(DURATIONS[0])
  const [showDurations, setShowDurations] = useState(false)
  const [reducedMotion, setReducedMotion] = useState(true)
  const transition = useRef<ViewTransition | null>(null)
  const screen = useRef<HTMLElement>(null)
  const status = connection === 'ready' ? snapshot?.status : undefined
  const welcome = status === 'DAILY_READY' || (status === 'LOCKED_IDLE' && !showDurations)
  const view = welcome ? 'welcome' : status === 'RUNNING' || status === 'PAUSED' ? 'meditation' : status ?? connection
  const hero = view === 'LOCKED_IDLE' || view === 'meditation'

  useEffect(() => meditation.subscribeReducedMotion(setReducedMotion), [])
  useEffect(() => { if (reducedMotion) transition.current?.skipTransition() }, [reducedMotion])
  useEffect(() => { screen.current?.querySelector('h1')?.focus({ preventScroll: true }) }, [view])
  function changePage(action: () => Promise<Result>) {
    if (busy || transition.current) return
    async function updatePage() {
      const next = await run(action)
      if (next?.status === 'DAILY_READY') setShowDurations(false)
    }
    if (reducedMotion || matchMedia('(prefers-reduced-motion: reduce)').matches || !document.startViewTransition) {
      void updatePage()
      return
    }
    const entry = document.startViewTransition(updatePage)
    transition.current = entry
    void entry.finished.finally(() => { transition.current = null })
  }
  function enterApp() {
    setShowDurations(false)
    void run(() => meditation.enterHome(snapshot?.sessionId ?? undefined))
  }
  async function quit() { if (await run(() => meditation.quit()) === null) window.close() }
  const exitButton = <button className="secondary" disabled={busy} onClick={() => void quit()}>退出软件</button>

  return <main className={`screen screen--${view}`} ref={screen}>
    {welcome && <WelcomePage completed={status === 'DAILY_READY'} busy={busy}
      onContinue={status === 'DAILY_READY' ? enterApp : () => setShowDurations(true)}/>}
    {hero && <div className="atmosphere" aria-hidden="true">
      <img src={view === 'meditation' ? sessionPortrait : portrait} alt="" fetchPriority="high"/>
    </div>}
    {hero && <header className="masthead">
      <div className="brand"><i aria-hidden="true"/>Meditation</div>
    </header>}
    {view === 'LOCKED_IDLE' && <>
      <section className="selection">
        <Intro/>
        <fieldset className="durations">
          <legend>选择冥想时长</legend>
          <div className="duration-options">
            {DURATIONS.map(minutes => <label key={minutes}>
              <input type="radio" name="duration" value={minutes} checked={duration === minutes} onChange={() => setDuration(minutes)}/>
              <span>{minutes} 分钟</span>
            </label>)}
          </div>
        </fieldset>
        <button className="primary start" aria-label={`开始 ${duration} 分钟冥想`} disabled={busy}
          onClick={() => changePage(() => meditation.start({ durationMinutes: duration }))}><Play/>开始冥想</button>
        <button className="secondary selection-back" disabled={busy} onClick={() => setShowDurations(false)}>
          <ArrowLeft aria-hidden="true"/>返回今日状态
        </button>
      </section>
      <footer className="benefits">{benefits.map(({ icon: Icon, title, text }) =>
        <div key={title}><Icon aria-hidden="true"/><p>{title}<small>{text}</small></p></div>)}</footer>
    </>}
    {view === 'meditation' && snapshot && <div className="session"><Intro compact/>
      <MeditationPage snapshot={snapshot} busy={busy} run={run}
        onEnd={() => changePage(() => {
          setShowDurations(true)
          return meditation.cancel(snapshot.sessionId ?? undefined)
        })}/>
    </div>}
    {status === 'HOME' && snapshot && <Workbench snapshot={snapshot} busy={busy} onQuit={() => void quit()}/>}
    {!hero && !welcome && status !== 'HOME' && <section className="simple">
      {view === 'loading' && <p role="status">正在连接冥想入口…</p>}
      {(view === 'error' || view === 'storage-error') && <><h1 tabIndex={-1}>{view === 'storage-error' ? '无法读取冥想记录' : '连接暂时中断'}</h1>
        <p>{view === 'storage-error' ? '请检查本机存储空间和目录权限，然后重试。' : '请重试或退出。'}</p>
        <div className="dialog-actions"><button className="primary" disabled={busy} onClick={() => void connect()}>重试</button>{exitButton}</div></>}
      {status === 'COMPLETED' && snapshot && <><BreathingOrb/><h1 tabIndex={-1}>这一刻，先留给自己。</h1>
        <p>你已完成本次 {snapshot.durationMinutes} 分钟冥想。</p><div className="dialog-actions"><button className="primary" disabled={busy}
          onClick={enterApp}>进入应用</button>{exitButton}</div></>}
      {status === 'SAVE_PENDING' && <><h1 tabIndex={-1}>本次冥想记录尚未保存</h1>
        <p>计时已完成。保持应用打开，重试即可保存本次进度。</p>
        <div className="dialog-actions"><button className="primary" disabled={busy} onClick={() => void run(() => meditation.retrySave())}>重试保存</button>{exitButton}</div></>}
    </section>}
    {error && <p className="action-error" role="alert">{error}</p>}
  </main>
}
