import type { HostLiveStatusResponse } from '@insight/api-client';
import { useEffect, useRef, useState } from 'react';

import { apiClient } from '@/requests';

const POLL_INTERVAL_MS = 500;
const STALE_AFTER_MS = 6_000;
const HOLD_LAST_BOX_MS = 2_500;

const EMPTY_BOXES: HostLiveStatusResponse['faceBoxes'] = [];

export interface HostLiveTracking {
  status?: HostLiveStatusResponse;
  faceBoxes: HostLiveStatusResponse['faceBoxes'];
}

/** Fast host-live polling for the live face-box overlay and freshest state text. */
export function useHostLiveTracking(roomId: string, enabled: boolean): HostLiveTracking {
  const [status, setStatus] = useState<HostLiveStatusResponse>();
  const [now, setNow] = useState(() => Date.now());
  const lastBoxRef = useRef<{
    boxes: HostLiveStatusResponse['faceBoxes'];
    until: number;
  }>({ boxes: EMPTY_BOXES, until: 0 });

  useEffect(() => {
    setStatus(undefined);
    setNow(Date.now());
    lastBoxRef.current = { boxes: EMPTY_BOXES, until: 0 };
    if (!roomId || !enabled) {
      return;
    }
    let cancelled = false;
    let timer: number | undefined;
    const poll = async (): Promise<void> => {
      if (document.hidden) {
        timer = window.setTimeout(() => void poll(), 1_000);
        return;
      }
      try {
        const response = await apiClient.hostLive.getHostLiveStatus({ id: roomId });
        if (!cancelled) {
          if (response.data.faceBoxes.length > 0) {
            lastBoxRef.current = {
              boxes: response.data.faceBoxes,
              until: Date.now() + HOLD_LAST_BOX_MS
            };
          }
          setStatus(response.data);
        }
      } catch {
        // The regular detail refresh owns persistent host-live error notifications.
      }
      if (cancelled) {
        return;
      }
      setNow(Date.now());
      timer = window.setTimeout(() => void poll(), POLL_INTERVAL_MS);
    };
    void poll();
    return () => {
      cancelled = true;
      if (timer !== undefined) {
        window.clearTimeout(timer);
      }
    };
  }, [enabled, roomId]);

  const sampleMs = status?.lastSampleAt ? Date.parse(status.lastSampleAt) : Number.NaN;
  const fresh = Number.isFinite(sampleMs) && now - sampleMs <= STALE_AFTER_MS;
  const latestBoxes = fresh ? (status?.faceBoxes ?? EMPTY_BOXES) : EMPTY_BOXES;
  const heldBoxes =
    fresh && status?.state !== 'host_absent' && now < lastBoxRef.current.until
      ? lastBoxRef.current.boxes
      : EMPTY_BOXES;
  return {
    status,
    faceBoxes: latestBoxes.length > 0 ? latestBoxes : heldBoxes
  };
}
