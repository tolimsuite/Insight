import type { CSSProperties, ReactElement, ReactNode } from 'react';

export interface CascadeProps {
  children: ReactNode;
  className?: string;
  delay?: number;
}

export function Cascade({ children, className, delay = 0 }: CascadeProps): ReactElement {
  const classes = ['insight-cascade', className].filter(Boolean).join(' ');
  const style = {
    '--insight-cascade-base-delay': `${Math.min(Math.max(delay, 0), 0.2)}s`
  } as CSSProperties;
  return (
    <div className={classes} style={style}>
      {children}
    </div>
  );
}
