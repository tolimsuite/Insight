import { getApiErrorMessage } from '@insight/site-utils';
import { useCallback, useEffect, useRef, useState } from 'react';

import { apiBasePath, axiosInstance } from '@/requests';

export interface ScreenshotUrlState {
  url?: string;
  loading: boolean;
  error?: string;
  reload: () => void;
}

export function useScreenshotUrl(
  deviceId: string,
  screenshotId: string | undefined
): ScreenshotUrlState {
  const [url, setUrl] = useState<string>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();
  const [nonce, setNonce] = useState(0);
  const urlRef = useRef<string | undefined>(undefined);

  const clearUrl = useCallback((): void => {
    if (urlRef.current) {
      URL.revokeObjectURL(urlRef.current);
      urlRef.current = undefined;
    }
    setUrl(undefined);
  }, []);

  useEffect(() => {
    if (!deviceId || !screenshotId) {
      clearUrl();
      setLoading(false);
      setError(undefined);
      return;
    }
    let canceled = false;
    setLoading(true);
    setError(undefined);
    axiosInstance
      .get<Blob>(
        `${apiBasePath}/endpoint-devices/${encodeURIComponent(deviceId)}/screenshots/${encodeURIComponent(screenshotId)}/content`,
        { responseType: 'blob', params: { t: Date.now() } }
      )
      .then((response) => {
        if (canceled) {
          return;
        }
        const nextUrl = URL.createObjectURL(response.data);
        if (urlRef.current) {
          URL.revokeObjectURL(urlRef.current);
        }
        urlRef.current = nextUrl;
        setUrl(nextUrl);
        setLoading(false);
      })
      .catch((reason: unknown) => {
        if (canceled) {
          return;
        }
        if (urlRef.current) {
          URL.revokeObjectURL(urlRef.current);
          urlRef.current = undefined;
        }
        setUrl(undefined);
        setError(getApiErrorMessage(reason, '无法加载截图内容。'));
        setLoading(false);
      });
    return () => {
      canceled = true;
    };
  }, [clearUrl, deviceId, nonce, screenshotId]);

  useEffect(
    () => () => {
      if (urlRef.current) {
        URL.revokeObjectURL(urlRef.current);
        urlRef.current = undefined;
      }
    },
    []
  );

  const reload = useCallback((): void => {
    setNonce((value) => value + 1);
  }, []);

  return { url, loading, error, reload };
}
