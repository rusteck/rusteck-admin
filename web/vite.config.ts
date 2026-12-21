import path from 'node:path'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'
import pkg from './package.json' with { type: 'json' }

/** Big libraries in chunks of their own: cached across deployments that only change app code, and no chunk passes 500 kB. */
const VENDOR_CHUNKS: [name: string, packages: string[]][] = [
  ['react', ['react', 'react-dom', 'scheduler']],
  ['router', ['react-router']],
  ['base-ui', ['@base-ui/react', '@base-ui/utils', '@floating-ui/core', '@floating-ui/dom', '@floating-ui/react-dom', '@floating-ui/utils', 'tabbable']],
  ['query', ['@tanstack/query-core', '@tanstack/react-query']],
]
const packagePath = (name: string) => new RegExp(`[\\\\/]node_modules[\\\\/]${name.replace('/', '[\\\\/]')}[\\\\/]`)

export default defineConfig({
  plugins: [react(), tailwindcss()],
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  build: {
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: VENDOR_CHUNKS.map(([name, packages]) => {
            const paths = packages.map(packagePath)
            return { name, test: (id: string) => paths.some((p) => p.test(id)) }
          }),
        },
      },
    },
  },
  resolve: { alias: { '@': path.resolve(import.meta.dirname, './src') } },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
  },
  server: {
    proxy: { '/api': 'http://localhost:8080', '/swagger-ui': 'http://localhost:8080', '/api-docs': 'http://localhost:8080', '/uploads': 'http://localhost:8080' },
  },
})
