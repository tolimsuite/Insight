import { apiClient } from '@insight/api-client';
import type {
  CurrentMonitoringResponse,
  HostLiveStatusResponse,
  RoomResponse
} from '@insight/api-client';

import { isApiErrorCode } from './api-error';

export interface RoomOverview {
  room: RoomResponse;
  status?: CurrentMonitoringResponse;
  hostLive?: HostLiveStatusResponse;
}

let hostLiveDisabled = false;

export async function listAllRooms(): Promise<RoomResponse[]> {
  const rooms: RoomResponse[] = [];
  const size = 100;
  let page = 1;
  for (;;) {
    const { data } = await apiClient.rooms.listRooms({ page, size });
    rooms.push(...data.items);
    if (data.items.length === 0 || rooms.length >= data.total) {
      return rooms;
    }
    page += 1;
  }
}

export async function fetchRoomOverview(room: RoomResponse): Promise<RoomOverview> {
  const [status, hostLive] = await Promise.allSettled([
    apiClient.monitoring.getCurrentRoomStatus({ id: room.id }),
    hostLiveDisabled
      ? Promise.resolve<HostLiveStatusResponse | undefined>(undefined)
      : fetchHostLive(room.id)
  ]);
  return {
    room,
    status: status.status === 'fulfilled' ? status.value.data : undefined,
    hostLive: hostLive.status === 'fulfilled' ? hostLive.value : undefined
  };
}

async function fetchHostLive(roomId: string): Promise<HostLiveStatusResponse | undefined> {
  try {
    return (await apiClient.hostLive.getHostLiveStatus({ id: roomId })).data;
  } catch (error) {
    if (isApiErrorCode(error, 'HOST_LIVE_DISABLED')) {
      hostLiveDisabled = true;
    }
    return undefined;
  }
}

export async function fetchRoomOverviews(): Promise<RoomOverview[]> {
  const rooms = await listAllRooms();
  return Promise.all(rooms.map(fetchRoomOverview));
}
