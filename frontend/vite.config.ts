import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
  base: './',
  plugins: [react(), tailwindcss()],
  server: { proxy: { '/api': 'http://127.0.0.1:8787' } },
  build: {
    outDir: 'dist',
    rollupOptions: {
      output: {
        onlyExplicitManualChunks: true,
        manualChunks(id) {
          const module = id.replaceAll('\\', '/').split('/node_modules/').at(-1)
          if (module?.startsWith('three/examples/jsm/')) return 'three-addons'
          if (module === 'three/build/three.module.js') return 'three-webgl'
          if (module?.startsWith('three/')) return 'three-core'
          // Keep the chart extensions separate from their shared runtime.
          if (module && /^echarts\/lib\/(?:chart\/(?:heatmap|line|sankey|scatter)|component\/(?:legend|visualMap))\//.test(module)) return 'echarts-extensions'
          if (module?.startsWith('echarts/')) return 'echarts'
          if (module?.startsWith('zrender/')) return 'echarts-renderer'
          if (module?.startsWith('lightweight-charts/') || module?.startsWith('fancy-canvas/')) return 'lightweight-charts'
          if (module?.startsWith('@deck.gl/')) return `deck-${module.split('/')[1]}`
        },
      },
    },
  },
})
