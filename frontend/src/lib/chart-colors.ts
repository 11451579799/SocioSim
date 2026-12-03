import { useSession } from './store'

export interface ChartPalette {
  background: string
  inset: string
  text: string
  muted: string
  grid: string
  accent: string
  secondary: string
  positive: string
  negative: string
  blue: string
  violet: string
}

export const obsidianChartColors: ChartPalette = {
  background: '#1c1915',
  inset: '#13110e',
  text: '#f5ebda',
  muted: '#bfb19d',
  grid: '#302a22',
  accent: '#f09a60',
  secondary: '#e5bc74',
  positive: '#83c6ac',
  negative: '#ff9586',
  blue: '#82aedd',
  violet: '#b8a4ec',
}

export const daylightChartColors: ChartPalette = {
  background: '#fcf8f0',
  inset: '#ebe3d4',
  text: '#251e18',
  muted: '#63574a',
  grid: '#cfc1ae',
  accent: '#9e4627',
  secondary: '#8f5e1e',
  positive: '#216650',
  negative: '#a23729',
  blue: '#315d92',
  violet: '#654a91',
}

export function useChartColors(): ChartPalette {
  return useSession((state) => (state.theme === 'daylight' ? daylightChartColors : obsidianChartColors))
}
