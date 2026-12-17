import type { SeasonMeta } from '../api.ts'
import { seasonLabel } from '../selection.ts'
import { Dropdown } from './Dropdown.tsx'
import styles from './SeasonSelect.module.scss'

// Season picker. Every entry gets a fixed-width marker slot in front of the
// label, so the labels line up whether or not a season carries the red
// "incomplete data" dot.

/** Past season (anything but the newest) whose source data has gaps.
 *  `isComplete` can't be used for "finished": a season with missing results
 *  never becomes complete, so exactly the seasons we want to flag lack it. */
function flagged(s: SeasonMeta, newest: number): boolean {
  return s.dataIncomplete && s.season !== newest
}

const INCOMPLETE_TEXT = 'unvollständige Daten'

function Entry({ season, marked }: { season: number; marked: boolean }) {
  return (
    <>
      <span className={styles.marker} aria-hidden="true">
        {marked && <span className={styles.dot} title={INCOMPLETE_TEXT} />}
      </span>
      <span className={styles.label}>
        {seasonLabel(season)}
        {marked && <span className={styles.srOnly}> ({INCOMPLETE_TEXT})</span>}
      </span>
    </>
  )
}

export function SeasonSelect({
  seasons,
  value,
  onChange,
  labelId,
  className,
}: {
  /** Sorted ascending (as returned by the API); shown newest first. */
  seasons: SeasonMeta[]
  value: number
  onChange: (season: number) => void
  labelId: string
  className?: string
}) {
  const newest = seasons.at(-1)?.season ?? NaN
  const items = [...seasons].reverse().map((s) => ({
    value: s.season,
    content: <Entry season={s.season} marked={flagged(s, newest)} />,
  }))
  return (
    <Dropdown
      items={items}
      value={value}
      onChange={onChange}
      labelId={labelId}
      className={className}
      withMarker
    />
  )
}
