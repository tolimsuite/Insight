import type { NotificationStatsResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { useCallback, useEffect, useRef, useState } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

export interface NotificationStatsState {
  stats?: NotificationStatsResponse;
  loading: boolean;
  reload: (showSpinner?: boolean) => Promise<void>;
}

export function useNotificationStats(): NotificationStatsState {
  const [stats, setStats] = useState<NotificationStatsResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const requestSeq = useRef(0);

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    const seq = ++requestSeq.current;
    if (showSpinner) {
      setLoading(true);
    }
    try {
      const response = await apiClient.notifications.getNotificationStats();
      if (seq !== requestSeq.current) {
        return;
      }
      setStats(response.data);
      setError(undefined);
    } catch (reason) {
      if (seq !== requestSeq.current) {
        return;
      }
      setError(getApiErrorMessage(reason, '无法加载通知统计。'));
    } finally {
      if (seq === requestSeq.current) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-notifications-stats-error',
    title: '通知统计加载失败',
    error,
    onRetry: () => void load()
  });

  return { stats, loading, reload: load };
}
