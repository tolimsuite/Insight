import type { CurrentMonitoringResponse } from '@insight/api-client';
import { useEffect, useState } from 'react';

import { apiClient } from '@/requests';

const POLL_INTERVAL_MS = 1_000;

export interface LiveRoomStatus {
  status?: CurrentMonitoringResponse;
  now: number;
}

function sameStatus(previous: CurrentMonitoringResponse | undefined, next: CurrentMonitoringResponse): boolean {
  return (
    previous?.roomId === next.roomId &&
    previous.live === next.live &&
    previous.liveSessionId === next.liveSessionId &&
    previous.liveStartedAt === next.liveStartedAt &&
    previous.viewerCount === next.viewerCount &&
    previous.capturedAt === next.capturedAt
  );
}

/** Poll the latest captured room status and tick the live clock every second. */
export function useCurrentRoomStatus(roomId: string): LiveRoomStatus {
  const [status, setStatus] = useState<CurrentMonitoringResponse>();
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    setStatus(undefined);
    setNow(Date.now());
    if (!roomId) {
      return;
    }
    let cancelled = false;
    let timer: number | undefined;
    const poll = async (): Promise<void> => {
      if (document.hidden) {
        timer = window.setTimeout(() => void poll(), POLL_INTERVAL_MS);
        return;
      }
      try {
        const response = await apiClient.monitoring.getCurrentRoomStatus({ id: roomId });
        if (!cancelled) {
          setStatus((previous) => (sameStatus(previous, response.data) ? previous : response.data));
        }
      } catch {
        // The regular detail refresh owns persistent error notifications.
      }
      if (cancelled) {
        return;
      }
      timer = window.setTimeout(() => void poll(), POLL_INTERVAL_MS);
    };
    void poll();
    const clock = window.setInterval(() => {
      if (!document.hidden) {
        setNow(Date.now());
      }
    }, POLL_INTERVAL_MS);
    return () => {
      cancelled = true;
      if (timer !== undefined) {
        window.clearTimeout(timer);
      }
      window.clearInterval(clock);
    };
  }, [roomId]);

  return {
    status: status?.roomId === roomId ? status : undefined,
    now
  };
}
