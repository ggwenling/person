import { ArrowRight, Check, CircleDashed } from 'lucide-react'
import reference from './assets/welcome-reference.png'
import './welcome.css'

interface Props {
  completed: boolean
  busy: boolean
  onContinue: () => void
}

export function WelcomePage({ completed, busy, onContinue }: Props) {
  const metrics = [
    { label: '消耗 Token', icon: 'tokens' },
    { label: '冥想次数', icon: 'meditation', value: completed ? 1 : 0 },
    { label: '学习时长', icon: 'learning' },
    { label: '今日花费', icon: 'cost' },
  ]
  const StatusIcon = completed ? Check : CircleDashed

  return <div className="welcome">
    <img className="welcome-art" src={reference} alt="" fetchPriority="high"/>
    <article className="welcome-card" aria-labelledby="welcome-title">
      <h1 id="welcome-title" tabIndex={-1}>今天的状态<span className="welcome-rays" aria-hidden="true"/></h1>
      <dl className="welcome-metrics">
        {metrics.map(({ label, icon, value }) => <div key={label} className="welcome-metric">
          <span className={`welcome-metric-icon welcome-metric-icon--${icon}`} aria-hidden="true"/>
          <dt>{label}</dt>
          <dd>{value === undefined ? <span className="welcome-placeholder">未接入</span> : <><strong>{value}</strong> 次</>}</dd>
        </div>)}
      </dl>
      <div className="welcome-status">
        <span className="welcome-status-icon"><StatusIcon aria-hidden="true"/></span>
        <div>
          <h2>{completed ? '您已完成今日冥想' : '今日还没有冥想'}
            {completed && <span className="welcome-rays" aria-hidden="true"/>}
          </h2>
          <p>{completed ? '很棒！保持这份专注与平静。' : '留几分钟给自己，冥想完成后即可进入。'}</p>
        </div>
      </div>
      <button type="button" className="welcome-action" disabled={busy} onClick={onContinue}>
        {completed ? '进入应用' : '开启冥想'}<ArrowRight aria-hidden="true"/>
      </button>
    </article>
  </div>
}
