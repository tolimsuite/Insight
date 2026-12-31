import type { ReactElement } from 'react';

export interface AmbientGlowProps {
  className?: string;
  fixed?: boolean;
}

export function AmbientGlow({ className, fixed = false }: AmbientGlowProps): ReactElement {
  const classes = ['insight-ambient-glow', fixed ? 'insight-ambient-glow-fixed' : '', className]
    .filter(Boolean)
    .join(' ');
  return <div aria-hidden="true" className={classes} />;
}
