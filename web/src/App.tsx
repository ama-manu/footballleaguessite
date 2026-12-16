import { BrowserRouter, Link, Route, Routes } from 'react-router'
import { SWRConfig } from 'swr'

import { fetcher } from './api.ts'
import { Home } from './pages/Home.tsx'
import { LeaguePage } from './pages/LeaguePage.tsx'

function NotFound() {
  return (
    <main>
      <h1>Page not found</h1>
      <p>
        <Link to="/">All leagues</Link>
      </p>
    </main>
  )
}

export default function App() {
  return (
    <SWRConfig value={{ fetcher }}>
      <BrowserRouter>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/:country/:league" element={<LeaguePage />} />
          <Route path="*" element={<NotFound />} />
        </Routes>
      </BrowserRouter>
    </SWRConfig>
  )
}
