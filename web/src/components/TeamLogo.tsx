import { useState } from 'react'

// Icon URLs come straight from OpenLigaDB and some are dead links: fall back
// to an empty placeholder instead of the browser's broken-image icon.
export function TeamLogo({ url, className }: { url: string | null; className?: string }) {
  const [failed, setFailed] = useState(false)
  if (!url || failed) return <span className={className} aria-hidden="true" />
  return <img className={className} src={url} alt="" loading="lazy" onError={() => setFailed(true)} />
}
