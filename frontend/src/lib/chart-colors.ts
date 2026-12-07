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
  background: '#151920',
  inset: '#0c0f13',
  text: '#edeae2',
  muted: '#828c99',
  grid: 'rgba(255, 255, 255, 0.08)',
  accent: '#d96838',
  secondary: '#c9a461',
  positive: '#46a88c',
  negative: '#dc584e',
  blue: '#5c94ca',
  violet: '#9586c9',
}

export const daylightChartColors: ChartPalette = {
  background: '#fcfaf5',
  inset: '#ede8de',
  text: '#191d22',
  muted: '#626a73',
  grid: 'rgba(25, 29, 34, 0.1)',
  accent: '#c44820',
  secondary: '#8c6422',
  positive: '#0f766e',
  negative: '#b83227',
  blue: '#275b8c',
  violet: '#624e91',
}

export function useChartColors(): ChartPalette {
  return useSession((state) => (state.theme === 'daylight' ? daylightChartColors : obsidianChartColors))
}
