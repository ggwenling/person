import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { breathingFrame } from './breathing'
import { meditation } from './meditation-api'

// Draw the fine threads once. Only the finished layer scales with the breath.
function drawFilaments(canvas: HTMLCanvasElement) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const size = canvas.width
  const mid = size / 2
  ctx.clearRect(0, 0, size, size)
  const point = (a: number, band: number) => {
    const radius = mid * (.899 + .038 * Math.sin(3 * a + band * 3.8)
      + .024 * Math.cos(5 * a - band * 2) + .038 * (band - .5))
    return [mid + Math.cos(a) * radius, mid + Math.sin(a) * radius] as const
  }
  for (let row = 0; row < 32; row++) {
    const band = row / 31
    for (let i = 0; i < 912; i++) {
      const a = (i + (row % 2) * .5) * 2 * Math.PI / 912
      const [x, y] = point(a, band)
      const gleam = (.5 + .5 * Math.cos(4 * a - .8)) ** 5
      ctx.fillStyle = `rgba(241,217,183,${.16 + gleam * .58})`
      ctx.fillRect(x, y, 1.35, 1.35)
    }
  }
  for (let strand = 0; strand < 4; strand++) {
    ctx.beginPath()
    for (let i = 0; i <= 720; i++) {
      const [x, y] = point(i * Math.PI / 360, strand / 3)
      if (i === 0) ctx.moveTo(x, y)
      else ctx.lineTo(x, y)
    }
    ctx.strokeStyle = 'rgba(243,219,183,.26)'
    ctx.lineWidth = .8
    ctx.stroke()
  }
  for (const angle of [-1.55, -.17, 1.33, 2.98]) {
    const [x, y] = point(angle, .5)
    ctx.save()
    ctx.translate(x, y)
    ctx.rotate(angle + Math.PI / 2)
    ctx.scale(2.7, .88)
    const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, 26)
    glow.addColorStop(0, '#fff5de')
    glow.addColorStop(.09, '#ffe7c3ce')
    glow.addColorStop(.36, '#f3c89651')
    glow.addColorStop(1, '#d7a97600')
    ctx.fillStyle = glow
    ctx.fillRect(-26, -26, 52, 52)
    ctx.restore()
  }
  // Soft light follows the edge of the veil around each bright crossing.
  ctx.shadowColor = '#ffdaab'
  ctx.shadowBlur = 14
  for (let i = 0; i < 360; i++) {
    const a = i * Math.PI / 180
    const strength = (.5 + .5 * Math.cos(4 * a + .2)) ** 8
    ctx.beginPath()
    ctx.moveTo(...point(a, .48))
    ctx.lineTo(...point(a + Math.PI / 180, .48))
    ctx.lineWidth = 2.7
    ctx.strokeStyle = `rgba(255,227,191,${strength * .85})`
    ctx.stroke()
  }
}

export function BreathingOrb({ elapsedMs = 0, running = false }: { elapsedMs?: number; running?: boolean }) {
  const orb = useRef<HTMLCanvasElement>(null)
  const [reducedMotion, setReducedMotion] = useState(true)
  useEffect(() => {
    drawFilaments(orb.current!)
    return meditation.subscribeReducedMotion(setReducedMotion)
  }, [])
  useLayoutEffect(() => {
    const element = orb.current!
    const motion = matchMedia('(prefers-reduced-motion: no-preference)')
    let frame = 0
    const start = performance.now()
    function paint(now: number) {
      const lead = running ? Math.min(250, Math.max(0, now - start)) : 0
      const scale = motion.matches && !reducedMotion ? breathingFrame(elapsedMs + lead).scale : 1
      element.style.transform = `scale(${scale})`
      if (running && motion.matches && !reducedMotion && lead < 250) frame = requestAnimationFrame(paint)
    }
    function sync() { cancelAnimationFrame(frame); paint(performance.now()) }
    sync()
    motion.addEventListener('change', sync)
    return () => { cancelAnimationFrame(frame); motion.removeEventListener('change', sync) }
  }, [elapsedMs, running, reducedMotion])
  return <canvas ref={orb} className="orb" width="900" height="900" aria-hidden="true" />
}
