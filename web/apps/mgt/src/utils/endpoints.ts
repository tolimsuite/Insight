import type {
  BindingResponse,
  EndpointDeviceResponse,
  ScreenshotResponse
} from '@insight/api-client';

export interface BindingSummary {
  kind: string;
  kindLabel: string;
  kindColor: string;
  primary: string;
  secondary?: string;
}

export function platformLabel(platform: string): string {
  if (platform === 'douyin') {
    return '抖音';
  }
  return platform || '未知平台';
}

export function bindingSummary(binding: BindingResponse): BindingSummary {
  if (binding.kind === 'employee') {
    const employee = binding.employee;
    if (!employee) {
      return {
        kind: 'employee',
        kindLabel: '员工',
        kindColor: 'default',
        primary: '未关联员工'
      };
    }
    const department = employee.department?.trim();
    return {
      kind: 'employee',
      kindLabel: '员工',
      kindColor: 'default',
      primary: employee.name,
      secondary: department
        ? `工号 ${employee.employeeNumber} · ${department}`
        : `工号 ${employee.employeeNumber}`
    };
  }
  if (binding.kind === 'room') {
    const room = binding.room;
    if (!room) {
      return {
        kind: 'room',
        kindLabel: '直播间',
        kindColor: 'default',
        primary: '未关联直播间'
      };
    }
    const displayName = room.displayName?.trim();
    return {
      kind: 'room',
      kindLabel: '直播间',
      kindColor: 'default',
      primary: displayName || room.platformRoomId,
      secondary: `${platformLabel(room.platform)} · 房间 ${room.platformRoomId}`
    };
  }
  if (binding.kind === 'unbound') {
    return {
      kind: 'unbound',
      kindLabel: '未绑定',
      kindColor: 'default',
      primary: '未绑定'
    };
  }
  return {
    kind: binding.kind,
    kindLabel: binding.kind || '未知',
    kindColor: 'default',
    primary: binding.kind || '未知'
  };
}

export function deviceDisplayName(
  device: Pick<EndpointDeviceResponse, 'name' | 'deviceCode'>
): string {
  return device.name?.trim() || device.deviceCode;
}

export function employeeOptionLabel(employee: {
  name: string;
  employeeNumber: string;
}): string {
  return `${employee.name}（${employee.employeeNumber}）`;
}

const DEVICE_STATUS_LABELS: Record<string, string> = {
  active: '活跃',
  idle: '空闲',
  locked: '锁定',
  paused: '已暂停',
  unknown: '未知'
};

export function deviceStatusLabel(status: string): string {
  return DEVICE_STATUS_LABELS[status] ?? (status || '未知');
}

const COMMAND_TYPE_LABELS: Record<string, string> = {
  capture_snapshot: '旧版抓屏',
  message: '发送消息',
  start_recording: '开始录像',
  stop_recording: '停止录像'
};

export function commandTypeLabel(commandType: string): string {
  return COMMAND_TYPE_LABELS[commandType] ?? commandType;
}

const COMMAND_STATUS_LABELS: Record<string, string> = {
  pending: '待下发',
  delivered: '已下发',
  succeeded: '成功',
  failed: '失败'
};

const COMMAND_STATUS_COLORS: Record<string, string> = {
  pending: 'default',
  delivered: 'processing',
  succeeded: 'success',
  failed: 'error'
};

export function commandStatusLabel(status: string): string {
  return COMMAND_STATUS_LABELS[status] ?? status;
}

export function commandStatusColor(status: string): string {
  return COMMAND_STATUS_COLORS[status] ?? 'default';
}

export function commandResultSummary(result: object | null | undefined): string {
  if (!result) {
    return '—';
  }
  const text = JSON.stringify(result);
  return !text || text === '{}' ? '—' : text;
}

export interface CommandPayload {
  text?: unknown;
}

export function commandMessageText(payload: object | null | undefined): string {
  if (!payload) {
    return '—';
  }
  const text = (payload as CommandPayload).text;
  return typeof text === 'string' && text.trim().length > 0 ? text : '—';
}

const EVENT_KIND_LABELS: Record<string, string> = {
  process: '进程',
  activity: '活动',
  communication: '沟通',
  network: '上网',
  file: '文件',
  dlp: '防泄密',
  system: '系统'
};

export function eventKindLabel(kind: string): string {
  return EVENT_KIND_LABELS[kind] ?? kind;
}

export interface SeverityTag {
  label: string;
  color: string;
}

export function eventSeverityTag(severity: string | null | undefined): SeverityTag {
  switch (severity) {
    case 'info':
      return { label: '信息', color: 'default' };
    case 'warning':
      return { label: '警告', color: 'gold' };
    case 'high':
      return { label: '高危', color: 'orange' };
    case 'critical':
      return { label: '严重', color: 'red' };
    default:
      return { label: severity ?? '未分级', color: 'default' };
  }
}

const EVENT_SOURCE_LABELS: Record<string, string> = {
  browser_history: '浏览器历史',
  system_connection: '软件联网',
  browser: '浏览器窗口',
  http: '连接引擎请求',
  dns: 'DNS 解析',
  preconnect: '连接预建',
  dialer: '拨号',
  tcp_probe: 'TCP 探测'
};

export function eventSourceLabel(
  details: Record<string, unknown> | null | undefined
): string | null {
  const source = details?.source;
  if (typeof source !== 'string' || !source.trim()) {
    return null;
  }
  return EVENT_SOURCE_LABELS[source] ?? source;
}

export function eventDurationLabel(
  details: Record<string, unknown> | null | undefined
): string | null {
  const value = details?.durationSecs;
  return typeof value === 'number' && Number.isFinite(value) && value >= 0
    ? `${Math.round(value)} 秒`
    : null;
}

export function eventRemoteLabel(
  details: Record<string, unknown> | null | undefined
): string | null {
  const address =
    typeof details?.remoteAddress === 'string' ? details.remoteAddress.trim() : '';
  if (!address) {
    return null;
  }
  const port = details?.remotePort;
  return typeof port === 'number' || typeof port === 'string'
    ? `${address}:${port}`
    : address;
}

export const UNGROUPED_RECORDING_KEY = '__ungrouped__';
export const UNGROUPED_RECORDING_LABEL = '未分组';

export interface RecordingGroup {
  key: string;
  label: string;
  frames: ScreenshotResponse[];
}

function timestampOf(value: string): number {
  const parsed = Date.parse(value);
  return Number.isNaN(parsed) ? 0 : parsed;
}

export function groupRecordingFrames(frames: ScreenshotResponse[]): RecordingGroup[] {
  const groups = new Map<string, ScreenshotResponse[]>();
  for (const frame of frames) {
    const recordingId = frame.recordingId?.trim();
    const key = recordingId ? recordingId : UNGROUPED_RECORDING_KEY;
    const existing = groups.get(key);
    if (existing) {
      existing.push(frame);
    } else {
      groups.set(key, [frame]);
    }
  }
  const result = Array.from(groups.entries()).map(([key, items]) => ({
    key,
    label: key === UNGROUPED_RECORDING_KEY ? UNGROUPED_RECORDING_LABEL : key,
    frames: [...items].sort(
      (left, right) => timestampOf(left.capturedAt) - timestampOf(right.capturedAt)
    )
  }));
  const latestTimestamp = (group: RecordingGroup): number => {
    const last = group.frames[group.frames.length - 1];
    return last ? timestampOf(last.capturedAt) : 0;
  };
  return result.sort((left, right) => {
    const byTime = latestTimestamp(right) - latestTimestamp(left);
    return byTime !== 0 ? byTime : left.label.localeCompare(right.label);
  });
}

export function joinListInput(values: string[] | null | undefined): string {
  return (values ?? []).join('\n');
}

export function splitListInput(value: string | null | undefined): string[] {
  return (value ?? '')
    .split(/[\n,，]+/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0);
}

export function formatByteSize(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value) || value < 0) {
    return '—';
  }
  if (value < 1024) {
    return `${value} B`;
  }
  if (value < 1024 * 1024) {
    return `${(value / 1024).toFixed(1)} KB`;
  }
  return `${(value / (1024 * 1024)).toFixed(2)} MB`;
}
