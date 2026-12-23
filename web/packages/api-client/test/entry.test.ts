import { type AxiosAdapter, type InternalAxiosRequestConfig } from 'axios';
import { describe, expect, it } from 'vitest';

import { apiBasePath, createApiClient, createInsightAxiosInstance } from '../entry/api-client';

describe('api-client entry', () => {
  it('derives the API base path from the contract paths', () => {
    expect(apiBasePath).toBe('/apis/insight.tolim.cn/v1');
  });

  it('exposes one client for each generated API group', () => {
    const client = createApiClient();
    expect(Object.keys(client).sort()).toEqual([
      'analytics',
      'auth',
      'danmaku',
      'hostLive',
      'monitoring',
      'operations',
      'recordings',
      'rooms',
      'system',
    ]);
  });

  it('builds requests with the configured base URL and session credentials', async () => {
    const requests: InternalAxiosRequestConfig[] = [];
    const adapter: AxiosAdapter = async (config) => {
      requests.push(config);
      return { data: {}, status: 200, statusText: 'OK', headers: {}, config };
    };
    const instance = createInsightAxiosInstance({ baseUrl: 'https://insight.example' });
    instance.defaults.adapter = adapter;
    const client = createApiClient(instance);

    await client.system.health();

    expect(requests).toHaveLength(1);
    expect(requests[0]!.baseURL).toBe('https://insight.example');
    expect(requests[0]!.url).toBe('/apis/insight.tolim.cn/v1/health');
    expect(requests[0]!.withCredentials).toBe(true);
  });

  it('allows session credentials to be disabled', () => {
    expect(createInsightAxiosInstance({ withCredentials: false }).defaults.withCredentials).toBe(false);
  });
});
