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
  background: '#151514',
  inset: '#0c0c0b',
  text: '#efede8',
  muted: '#8a8881',
  grid: 'rgba(255, 255, 255, 0.08)',
  accent: '#d95d2b',
  secondary: '#c7a258',
  positive: '#3fa682',
  negative: '#d94f47',
  blue: '#5a8ec2',
  violet: '#9486c7',
}

export const daylightChartColors: ChartPalette = {
  background: '#ffffff',
  inset: '#f2efe8',
  text: '#141412',
  muted: '#6c6a64',
  grid: 'rgba(20, 20, 18, 0.09)',
  accent: '#d95326',
  secondary: '#b2822a',
  positive: '#168a76',
  negative: '#c63b30',
  blue: '#3272ab',
  violet: '#745db0',
}

export function useChartColors(): ChartPalette {
  return useSession((state) => (state.theme === 'daylight' ? daylightChartColors : obsidianChartColors))
}
