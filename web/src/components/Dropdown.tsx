import { useEffect, useId, useRef, useState } from 'react'
import type { KeyboardEvent, ReactNode } from 'react'

import styles from './Dropdown.module.scss'

// Custom dropdown (button + role="listbox", WAI-ARIA "select-only combobox"
// pattern). Used instead of a native <select> so options can hold markup and
// the open list can be styled.

export interface DropdownItem<T> {
  value: T
  content: ReactNode
}

export function Dropdown<T extends string | number>({
  items,
  value,
  onChange,
  labelId,
  className,
  withMarker = false,
}: {
  items: DropdownItem<T>[]
  value: T
  onChange: (value: T) => void
  labelId: string
  /** Extra class for the closed button (e.g. the page's .select look). */
  className?: string
  /** Content starts with a fixed-width marker slot; shift it left so the
   *  label text lines up with other controls. */
  withMarker?: boolean
}) {
  const listId = useId()
  const [open, setOpen] = useState(false)
  const [active, setActive] = useState(0)
  const rootRef = useRef<HTMLDivElement>(null)
  const listRef = useRef<HTMLUListElement>(null)

  const selectedIndex = Math.max(
    0,
    items.findIndex((it) => it.value === value),
  )
  const selected = items[selectedIndex]

  // Close on outside click.
  useEffect(() => {
    if (!open) return
    const onDown = (e: PointerEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) setOpen(false)
    }
    document.addEventListener('pointerdown', onDown)
    return () => document.removeEventListener('pointerdown', onDown)
  }, [open])

  // Keep the active option in view while navigating.
  useEffect(() => {
    if (!open) return
    listRef.current?.children[active]?.scrollIntoView({ block: 'nearest' })
  }, [open, active])

  const openList = () => {
    setActive(selectedIndex)
    setOpen(true)
  }

  const choose = (i: number) => {
    const it = items[i]
    setOpen(false)
    if (it && it.value !== value) onChange(it.value)
  }

  const onKeyDown = (e: KeyboardEvent) => {
    const last = items.length - 1
    if (!open) {
      if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
        e.preventDefault()
        openList()
      }
      return
    }
    const moves: Record<string, number> = {
      ArrowDown: Math.min(active + 1, last),
      ArrowUp: Math.max(active - 1, 0),
      Home: 0,
      End: last,
      PageDown: Math.min(active + 10, last),
      PageUp: Math.max(active - 10, 0),
    }
    if (e.key in moves) {
      e.preventDefault()
      setActive(moves[e.key])
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      choose(active)
    } else if (e.key === 'Escape') {
      e.preventDefault()
      setOpen(false)
    } else if (e.key === 'Tab') {
      setOpen(false)
    }
  }

  const optionId = (i: number) => `${listId}-${i}`
  const marker = withMarker ? styles.withMarker : ''

  return (
    <div className={styles.root} ref={rootRef}>
      <button
        type="button"
        role="combobox"
        className={`${className ?? ''} ${styles.button} ${marker}`}
        aria-labelledby={labelId}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        aria-activedescendant={open ? optionId(active) : undefined}
        onClick={() => (open ? setOpen(false) : openList())}
        onKeyDown={onKeyDown}
      >
        <span className={styles.stack}>
          <span className={styles.entry}>{selected?.content}</span>
          {/* Invisible copies of every option: the button takes the width of
              the widest one, so it doesn't jump when the selection changes. */}
          {items.map((it) => (
            <span key={it.value} className={`${styles.entry} ${styles.sizer}`} aria-hidden="true">
              {it.content}
            </span>
          ))}
        </span>
      </button>
      {open && (
        <ul ref={listRef} id={listId} role="listbox" aria-labelledby={labelId} className={styles.list}>
          {items.map((it, i) => (
            <li
              key={it.value}
              id={optionId(i)}
              role="option"
              aria-selected={i === selectedIndex}
              className={`${styles.option} ${marker} ${i === active ? styles.active : ''}`}
              onPointerMove={() => setActive(i)}
              onClick={() => choose(i)}
            >
              <span className={styles.entry}>{it.content}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
