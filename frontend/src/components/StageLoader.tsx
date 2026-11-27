import type { CSSProperties } from 'react'
import './StageLoader.css'

interface StageLoaderProps {
  active: boolean
  title: string
  detail?: string
  progress?: number
}

const centerX = 230
const plateSpacing = 54
const plates = ['bank', 'credit', 'supply']
const relay = 'M82 180 L149 151 L204 155 L230 138 V84 L289 60 L337 72 L376 55'

function contour(level: number, plate: number) {
  const radius = 32 + level * 21
  return Array.from({ length: 64 }, (_, index) => {
    const angle = index * Math.PI / 32
    const relief = 1 + .14 * Math.sin(angle * 3 + plate * .72) + .08 * Math.cos(angle * 5 - level * .24)
    const x = centerX + Math.cos(angle) * radius * relief
    const y = Math.sin(angle) * radius * .28 * relief + (x - centerX) * -.085
    return `${index === 0 ? 'M' : 'L'}${x.toFixed(1)} ${y.toFixed(1)}`
  }).join(' ') + ' Z'
}

const topography = plates.map((plate, index) => ({
  plate,
  centerY: 192 - index * plateSpacing,
  contours: Array.from({ length: 7 }, (_, level) => contour(level, index)),
}))

const terrain = <svg className="stage-loader__topography" viewBox="0 0 460 248" aria-hidden="true">
  <path className="stage-loader__datum" d="M38 192H422M38 138H422M38 84H422M230 26V222M94 57V206M366 43V191" />
  {topography.map(({ plate, centerY, contours }) => <g key={plate} transform={`translate(0 ${centerY})`}>
    <g className="stage-loader__plate" data-plate={plate}>
      {contours.map((path, index) => <path key={index} d={path} className={index === contours.length - 1 ? 'stage-loader__rim' : undefined} />)}
    </g>
  </g>)}
  <path className="stage-loader__route" d={relay} />
  <path className="stage-loader__completed" d={relay} pathLength="100" />
  <path className="stage-loader__pulse" d={relay} pathLength="100" />
  <g className="stage-loader__nodes">
    <circle cx="82" cy="180" r="3" />
    <circle cx="149" cy="151" r="3" />
    <circle cx="204" cy="155" r="2.5" />
    <circle cx="230" cy="138" r="4" />
    <circle cx="230" cy="84" r="5" />
    <circle cx="289" cy="60" r="3" />
    <circle cx="376" cy="55" r="3" />
  </g>
</svg>

export default function StageLoader({ active, title, detail, progress }: StageLoaderProps) {
  const percent = progress === undefined ? undefined : Math.round(progress * 100)

  return <div className="stage-loader" data-active={active} aria-hidden={!active}
    style={progress === undefined ? undefined : { '--stage-progress': progress } as CSSProperties}>
    <div className="stage-loader__instrument">
      {terrain}
      <div className="stage-loader__readout">
        <div role="status" className="stage-loader__status">
          <strong>{title}</strong>
          {detail && <span>{detail}</span>}
        </div>
        {percent !== undefined && <span className="stage-loader__percent" aria-hidden="true">{percent}<small>%</small></span>}
        <div
          className="stage-loader__meter"
          role="progressbar"
          aria-label={title}
          aria-valuenow={percent}
        ><span /></div>
      </div>
    </div>
  </div>
}
