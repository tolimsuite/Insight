import { useEffect, useRef } from 'react';

export function useVisibleInterval(
  callback: () => void,
  intervalMs: number,
  enabled = true
): void {
  const callbackRef = useRef(callback);
  useEffect(() => {
    callbackRef.current = callback;
  }, [callback]);
  useEffect(() => {
    if (!enabled) {
      return;
    }
    let timer: number | undefined;
    const tick = (): void => {
      if (!document.hidden) {
        callbackRef.current();
      }
    };
    const stop = (): void => {
      if (timer !== undefined) {
        window.clearInterval(timer);
        timer = undefined;
      }
    };
    const start = (): void => {
      if (timer === undefined) {
        timer = window.setInterval(tick, intervalMs);
      }
    };
    const handleVisibility = (): void => {
      if (document.hidden) {
        stop();
      } else {
        tick();
        start();
      }
    };
    if (!document.hidden) {
      start();
    }
    document.addEventListener('visibilitychange', handleVisibility);
    return () => {
      document.removeEventListener('visibilitychange', handleVisibility);
      stop();
    };
  }, [enabled, intervalMs]);
}
