import type { CSSProperties, ReactElement, ReactNode } from 'react';

export interface RevealProps {
  children: ReactNode;
  className?: string;
  delay?: number;
}

export function Reveal({ children, className, delay = 0 }: RevealProps): ReactElement {
  const classes = ['insight-reveal', className].filter(Boolean).join(' ');
  const style = { animationDelay: `${Math.min(Math.max(delay, 0), 0.2)}s` } as CSSProperties;
  return (
    <div className={classes} style={style}>
      {children}
    </div>
  );
}
