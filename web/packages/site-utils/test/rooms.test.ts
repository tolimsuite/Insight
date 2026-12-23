import type { RoomResponse } from '@insight/api-client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const ROOM = { id: 'room-1' } as RoomResponse;
const DISABLED = { response: { data: { code: 'HOST_LIVE_DISABLED' }, status: 503 } };

describe('host-live overview loading', () => {
  beforeEach(() => {
    vi.resetModules();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('stops requesting host-live after HOST_LIVE_DISABLED', async () => {
    const { apiClient } = await import('@insight/api-client');
    const { fetchRoomOverview } = await import('../src/rooms');
    const status = vi.spyOn(apiClient.monitoring, 'getCurrentRoomStatus').mockResolvedValue({ data: {} } as never);
    const hostLive = vi.spyOn(apiClient.hostLive, 'getHostLiveStatus').mockRejectedValue(DISABLED);

    const first = await fetchRoomOverview(ROOM);
    const second = await fetchRoomOverview(ROOM);

    expect(hostLive).toHaveBeenCalledTimes(1);
    expect(status).toHaveBeenCalledTimes(2);
    expect(first.hostLive).toBeUndefined();
    expect(second.hostLive).toBeUndefined();
  });

  it('keeps retrying after an unrelated host-live error', async () => {
    const { apiClient } = await import('@insight/api-client');
    const { fetchRoomOverview } = await import('../src/rooms');
    vi.spyOn(apiClient.monitoring, 'getCurrentRoomStatus').mockResolvedValue({ data: {} } as never);
    const hostLive = vi
      .spyOn(apiClient.hostLive, 'getHostLiveStatus')
      .mockRejectedValueOnce({ response: { data: { code: 'INTERNAL_ERROR' }, status: 500 } })
      .mockResolvedValue({ data: { state: 'host_present' } } as never);

    const first = await fetchRoomOverview(ROOM);
    const second = await fetchRoomOverview(ROOM);

    expect(hostLive).toHaveBeenCalledTimes(2);
    expect(first.hostLive).toBeUndefined();
    expect(second.hostLive?.state).toBe('host_present');
  });
});
