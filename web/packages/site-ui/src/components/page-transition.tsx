import type { ReactElement, ReactNode } from 'react';

export interface PageTransitionProps {
  children: ReactNode;
  transitionKey: string;
  className?: string;
}

export function PageTransition({
  children,
  transitionKey,
  className
}: PageTransitionProps): ReactElement {
  const classes = ['insight-page-transition', className].filter(Boolean).join(' ');
  return (
    <div key={transitionKey} className={classes}>
      {children}
    </div>
  );
}
