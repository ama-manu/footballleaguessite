import { BrowserRouter, Link, Route, Routes } from 'react-router'
import { SWRConfig } from 'swr'

import { fetcher } from './api.ts'
import { Layout } from './components/Layout.tsx'
import { Home } from './pages/Home.tsx'
import { LeaguePage } from './pages/LeaguePage.tsx'

function NotFound() {
  return (
    <>
      <h1>Seite nicht gefunden</h1>
      <p>
        <Link to="/">Zu allen Ligen</Link>
      </p>
    </>
  )
}

export default function App() {
  return (
    <SWRConfig value={{ fetcher }}>
      <BrowserRouter>
        <Layout>
          <Routes>
            <Route path="/" element={<Home />} />
            <Route path="/:country/:league" element={<LeaguePage />} />
            <Route path="*" element={<NotFound />} />
          </Routes>
        </Layout>
      </BrowserRouter>
    </SWRConfig>
  )
}
