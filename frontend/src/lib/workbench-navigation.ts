import { createContext } from 'react'
import type { Workbench } from './store'

export const WorkbenchNavigation = createContext<(tab: Workbench) => void>(() => {})
