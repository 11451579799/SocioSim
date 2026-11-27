const numberFormat = new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 6 })

export function fmt(value: number | null | undefined, digits = 2): string {
  if (value == null || !Number.isFinite(value)) return '—'
  return numberFormat.format(Number(value.toFixed(digits)))
}

export function pct(value: number | null | undefined, digits = 2): string {
  return value == null || !Number.isFinite(value) ? '—' : `${fmt(value * 100, digits)}%`
}

export function signed(value: number | null | undefined, digits = 2, suffix = ''): string {
  return value == null || !Number.isFinite(value) ? '—' : `${value > 0 ? '+' : ''}${fmt(value, digits)}${suffix}`
}
