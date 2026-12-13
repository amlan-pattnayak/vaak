import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { defineConfig } from 'vite'
import { fileURLToPath } from 'node:url'
import { copyFileSync, existsSync } from 'node:fs'
import { resolve } from 'node:path'

// Builds the standalone Custom Tally Installer UI into dist-installer/ reusing vaak-settings's
// exact Gesso components, Tally theme tokens, Phosphor icons, and brand marks.
export default defineConfig({
  base: './',
  plugins: [
    react(),
    tailwindcss(),
    {
      name: 'copy-installer-index',
      closeBundle() {
        const outDir = fileURLToPath(new URL('./dist-installer', import.meta.url))
        const src = resolve(outDir, 'installer.html')
        const dst = resolve(outDir, 'index.html')
        if (existsSync(src)) copyFileSync(src, dst)
      },
    },
  ],
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  build: {
    outDir: 'dist-installer',
    emptyOutDir: true,
    rollupOptions: {
      input: fileURLToPath(new URL('./installer.html', import.meta.url)),
    },
  },
})
