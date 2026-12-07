import * as Tabs from '@radix-ui/react-tabs'
import { useRef } from 'react'
import type { ComponentProps, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { useFluidIndicator } from '../lib/morph'

export function MorphTabList({
  className,
  children,
  indicatorClassName,
  ...props
}: ComponentProps<typeof Tabs.List> & {
  indicatorClassName?: string
  children: ReactNode
}) {
  const listRef = useRef<HTMLDivElement>(null)
  const indicatorRef = useRef<HTMLSpanElement>(null)

  useFluidIndicator(listRef, indicatorRef, '[data-state="active"]')

  return (
    <Tabs.List ref={listRef} className={cn('subtabs morph-track', className)} {...props}>
      <span ref={indicatorRef} className={cn('morph-pill', indicatorClassName)} aria-hidden="true" />
      {children}
    </Tabs.List>
  )
}
