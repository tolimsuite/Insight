import { apiClient } from '@insight/api-client';
import type {
  CurrentMonitoringResponse,
  HostLiveStatusResponse,
  RoomResponse
} from '@insight/api-client';

export interface RoomOverview {
  room: RoomResponse;
  status?: CurrentMonitoringResponse;
  hostLive?: HostLiveStatusResponse;
}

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
    apiClient.hostLive.getHostLiveStatus({ id: room.id })
  ]);
  return {
    room,
    status: status.status === 'fulfilled' ? status.value.data : undefined,
    hostLive: hostLive.status === 'fulfilled' ? hostLive.value.data : undefined
  };
}

export async function fetchRoomOverviews(): Promise<RoomOverview[]> {
  const rooms = await listAllRooms();
  return Promise.all(rooms.map(fetchRoomOverview));
}
