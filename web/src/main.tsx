import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App.tsx'
import '@fontsource/nanum-gothic/latin-400.css'
import '@fontsource/nanum-gothic/latin-700.css'
import '@fontsource/nanum-gothic/latin-800.css'
import './styles/global.scss'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
