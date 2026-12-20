import { useLayoutEffect, useRef, useState } from 'react'
import type { PointerEvent } from 'react'

import type { TeamMatchday } from '../api.ts'
import styles from './PositionChart.module.scss'

// Table position after each matchday (single series, so no legend). Position
// 1 is at the top. A crosshair snaps to the nearest matchday and shows a
// tooltip; the final position is labelled at the line end.

const HEIGHT = 220
const PAD = { top: 12, right: 40, bottom: 28, left: 32 }

export function PositionChart({
  track,
  teamCount,
  matchdayCount,
}: {
  track: TeamMatchday[]
  teamCount: number
  matchdayCount: number
}) {
  const ref = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(0)
  const [hover, setHover] = useState<number | null>(null)

  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(([e]) => setWidth(e.contentRect.width))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  const plotW = Math.max(width - PAD.left - PAD.right, 1)
  const plotH = HEIGHT - PAD.top - PAD.bottom
  const lastMd = Math.max(matchdayCount, 2)
  const x = (md: number) => PAD.left + ((md - 1) / (lastMd - 1)) * plotW
  const y = (pos: number) => PAD.top + ((pos - 1) / Math.max(teamCount - 1, 1)) * plotH

  const yTicks = [...new Set([1, 5, 10, 15, 20].filter((t) => t < teamCount).concat(teamCount))]
  const xTicks = [1, ...Array.from({ length: Math.floor(lastMd / 5) }, (_, i) => (i + 1) * 5)].filter(
    (t) => t <= lastMd,
  )
  const path = track.map((d, i) => `${i === 0 ? 'M' : 'L'}${x(d.matchday)},${y(d.position)}`).join(' ')
  const last = track.at(-1)
  const hovered = hover !== null ? track[hover] : undefined

  const onMove = (e: PointerEvent<SVGRectElement>) => {
    const rect = e.currentTarget.getBoundingClientRect()
    const md = 1 + ((e.clientX - rect.left) / rect.width) * (lastMd - 1)
    let best = 0
    track.forEach((d, i) => {
      if (Math.abs(d.matchday - md) < Math.abs(track[best].matchday - md)) best = i
    })
    setHover(best)
  }

  const summary = last
    ? `Platzierungsverlauf: nach dem ${last.matchday}. Spieltag Platz ${last.position} von ${teamCount}, ` +
      `bester Platz ${Math.min(...track.map((d) => d.position))}, schlechtester Platz ${Math.max(...track.map((d) => d.position))}.`
    : 'Keine Daten'

  return (
    <div ref={ref} className={styles.root}>
      {width > 0 && (
        <svg width={width} height={HEIGHT} role="img" aria-label={summary} className={styles.svg}>
          {Array.from({ length: teamCount }, (_, i) => i + 1).map((p) => (
            <line key={`h${p}`} x1={PAD.left} x2={PAD.left + plotW} y1={y(p)} y2={y(p)} className={styles.grid} />
          ))}
          {Array.from({ length: lastMd }, (_, i) => i + 1).map((md) => (
            <line key={`v${md}`} x1={x(md)} x2={x(md)} y1={PAD.top} y2={PAD.top + plotH} className={styles.grid} />
          ))}
          {yTicks.map((t) => (
            <text key={t} x={PAD.left - 8} y={y(t)} className={styles.yTick}>
              {t}
            </text>
          ))}
          {xTicks.map((t) => (
            <text key={t} x={x(t)} y={HEIGHT - 8} className={styles.xTick}>
              {t}
            </text>
          ))}

          {hovered && <line x1={x(hovered.matchday)} x2={x(hovered.matchday)} y1={PAD.top} y2={PAD.top + plotH} className={styles.crosshair} />}
          <path d={path} className={styles.line} />
          {last && (
            <>
              <circle cx={x(last.matchday)} cy={y(last.position)} r={4} className={styles.dot} />
              <text x={x(last.matchday) + 9} y={y(last.position)} className={styles.endLabel}>
                {last.position}.
              </text>
            </>
          )}
          {hovered && hovered !== last && (
            <circle cx={x(hovered.matchday)} cy={y(hovered.position)} r={4} className={styles.dot} />
          )}

          <rect
            x={PAD.left}
            y={0}
            width={plotW}
            height={HEIGHT}
            fill="transparent"
            onPointerMove={onMove}
            onPointerLeave={() => setHover(null)}
          />
        </svg>
      )}
      {hovered && (
        <div
          className={styles.tooltip}
          style={{
            left: Math.min(Math.max(x(hovered.matchday), 70), width - 70),
            top: y(hovered.position) > HEIGHT / 2 ? PAD.top : HEIGHT - PAD.bottom - 56,
          }}
          aria-hidden="true"
        >
          <strong>Platz {hovered.position}</strong>
          <span>
            {hovered.matchday}. Spieltag · {hovered.points} Pkt
          </span>
        </div>
      )}
    </div>
  )
}
