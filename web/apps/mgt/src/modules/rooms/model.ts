import type { CreateRoomRequest, RoomResponse, UpdateRoomRequest } from '@insight/api-client';

export interface RoomFormValues {
  platform: string;
  platformRoomId: string;
  displayName?: string;
  roomUrl?: string;
  enabled: boolean;
  pollIntervalSecs: number;
}

export const DEFAULT_ROOM_FORM_VALUES: RoomFormValues = {
  platform: 'douyin',
  platformRoomId: '',
  enabled: true,
  pollIntervalSecs: 30
};

export function roomFormValues(room?: RoomResponse | null): RoomFormValues {
  if (!room) {
    return { ...DEFAULT_ROOM_FORM_VALUES };
  }
  return {
    platform: room.platform,
    platformRoomId: room.platformRoomId,
    displayName: room.displayName ?? undefined,
    roomUrl: room.roomUrl ?? undefined,
    enabled: room.enabled,
    pollIntervalSecs: room.pollIntervalSecs
  };
}

export function buildCreateRoomRequest(values: RoomFormValues): CreateRoomRequest {
  return {
    displayName: values.displayName?.trim() || null,
    roomUrl: values.roomUrl?.trim() || null,
    enabled: values.enabled,
    pollIntervalSecs: values.pollIntervalSecs,
    platform: values.platform,
    platformRoomId: values.platformRoomId.trim()
  };
}

export function buildUpdateRoomRequest(values: RoomFormValues): UpdateRoomRequest {
  return {
    displayName: values.displayName?.trim() || null,
    roomUrl: values.roomUrl?.trim() || null,
    enabled: values.enabled,
    pollIntervalSecs: values.pollIntervalSecs
  };
}
