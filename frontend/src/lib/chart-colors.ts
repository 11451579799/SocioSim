import { useSession } from './store'

const obsidian = {
  background: '#10141c', inset: '#0c1016', text: '#eef1f6', muted: '#a0aabc', grid: '#283040',
  accent: '#d4a84b', positive: '#00c087', negative: '#f6465d', blue: '#75a9f7', violet: '#b8a4ec',
}

const daylight: typeof obsidian = {
  background: '#ffffff', inset: '#f8f6f0', text: '#141820', muted: '#555c69', grid: '#dedbd1',
  accent: '#8b5d13', positive: '#007a57', negative: '#be283f', blue: '#315da7', violet: '#714ba7',
}

export function useChartColors() {
  return useSession((state) => state.theme === 'daylight' ? daylight : obsidian)
}
