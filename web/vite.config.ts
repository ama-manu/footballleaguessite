import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// https://vite.dev/config/
// Dev server mirrors the nginx setup: /api/... is proxied unchanged to a
// locally running backend (`LISTEN_ADDR=127.0.0.1:8080 cargo run -- serve`).
// Override the target with VITE_API_TARGET if 8080 is taken.
export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      '/api': process.env.VITE_API_TARGET ?? 'http://127.0.0.1:8080',
    },
  },
})
