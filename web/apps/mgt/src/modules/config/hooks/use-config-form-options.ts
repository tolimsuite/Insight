import type {
  PlatformAccountResponse,
  RecordingScheduleResponse,
  SavedProxyResponse
} from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { useCallback, useEffect, useState } from 'react';

import { apiClient } from '@/requests';

export interface ConfigFormOptions {
  accounts: PlatformAccountResponse[];
  schedules: RecordingScheduleResponse[];
  proxies: SavedProxyResponse[];
  loading: boolean;
  error?: string;
  reload: () => Promise<void>;
}

export function useConfigFormOptions(): ConfigFormOptions {
  const [accounts, setAccounts] = useState<PlatformAccountResponse[]>([]);
  const [schedules, setSchedules] = useState<RecordingScheduleResponse[]>([]);
  const [proxies, setProxies] = useState<SavedProxyResponse[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const reload = useCallback(async (): Promise<void> => {
    setLoading(true);
    try {
      const [accountsResponse, schedulesResponse, proxiesResponse] = await Promise.all([
        apiClient.configuration.listAccounts({ page: 1, size: 100 }),
        apiClient.configuration.listSchedules({ page: 1, size: 100 }),
        apiClient.configuration.listProxies({ page: 1, size: 100 })
      ]);
      setAccounts(accountsResponse.data.items);
      setSchedules(schedulesResponse.data.items);
      setProxies(proxiesResponse.data.items);
      setError(undefined);
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法加载配置表单选项。'));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  return { accounts, schedules, proxies, loading, error, reload };
}
