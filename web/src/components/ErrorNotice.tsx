import { ApiError } from '../api.ts'

export function ErrorNotice({ error }: { error: unknown }) {
  if (error instanceof ApiError && error.status === 503) {
    return <p role="status">The data has not been synchronised yet. Please try again in a few minutes.</p>
  }
  if (error instanceof ApiError && error.status === 404) {
    return <p role="alert">Not found.</p>
  }
  return <p role="alert">Could not load data.</p>
}
