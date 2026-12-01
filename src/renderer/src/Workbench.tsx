import type { Snapshot } from '../../shared/meditation-contracts'
import { knownSessionMinutes } from './workbench-state'
import './workbench.css'

interface Props {
  snapshot: Snapshot
  busy: boolean
  onQuit: () => void
}

export function Workbench({ snapshot, busy, onQuit }: Props) {
  const minutes = knownSessionMinutes(snapshot)

  return <section className="workbench" aria-labelledby="workbench-title">
    <header className="workbench-bar">
      <div className="workbench-brand">
        <i aria-hidden="true"/>
        <span>冥想入口</span>
      </div>
      <h1 id="workbench-title" tabIndex={-1}>工作台</h1>
      <button type="button" className="secondary workbench-exit" disabled={busy} onClick={onQuit}>退出软件</button>
    </header>
    <div className="workbench-body">
      <section className="workbench-status" aria-labelledby="workbench-today">
        <p className="workbench-kicker">今日</p>
        <h2 id="workbench-today">冥想已完成</h2>
        <p className="workbench-lead">{minutes === null
          ? '欢迎回来。今日记录只标记完成，不含分钟数。'
          : '欢迎回来。'}</p>
        <dl className="workbench-facts">
          <div>
            <dt>今日冥想</dt>
            <dd>已完成</dd>
          </div>
          <div>
            <dt>所选时长</dt>
            <dd>{minutes === null
              ? '没有分钟数'
              : <><span className="workbench-num">{minutes}</span> 分钟</>}</dd>
          </div>
        </dl>
      </section>
      <section className="workbench-stage" aria-labelledby="workbench-stage-kicker workbench-stage-title">
        <div className="workbench-stage-copy">
          <p id="workbench-stage-kicker" className="workbench-kicker">预留区域</p>
          <h2 id="workbench-stage-title">还是空的</h2>
          <p className="workbench-note">日常工具以后放在这里。现在这里是空的，没有可以点击的功能。</p>
        </div>
      </section>
    </div>
  </section>
}
