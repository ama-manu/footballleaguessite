import { BrowserRouter, Link, Route, Routes } from 'react-router'
import { SWRConfig } from 'swr'

import { fetcher } from './api.ts'
import { Layout } from './components/Layout.tsx'
import { Home } from './pages/Home.tsx'
import { CountryEntry } from './pages/CountryEntry.tsx'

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
            <Route path="/:country/:slug" element={<CountryEntry />} />
            <Route path="*" element={<NotFound />} />
          </Routes>
        </Layout>
      </BrowserRouter>
    </SWRConfig>
  )
}
