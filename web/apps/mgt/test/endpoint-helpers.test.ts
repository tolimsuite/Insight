import { describe, expect, test } from 'bun:test';
import type { ScreenshotResponse } from '@insight/api-client';

import {
  UNGROUPED_RECORDING_KEY,
  UNGROUPED_RECORDING_LABEL,
  bindingSummary,
  commandMessageText,
  commandResultSummary,
  commandStatusColor,
  commandStatusLabel,
  commandTypeLabel,
  employeeOptionLabel,
  eventKindLabel,
  eventSeverityTag,
  formatByteSize,
  groupRecordingFrames,
  joinListInput,
  platformLabel,
  splitListInput
} from '../src/utils/endpoints';

function frame(
  id: string,
  capturedAt: string,
  recordingId: string | null = null
): ScreenshotResponse {
  return {
    id,
    deviceId: 'device-1',
    frameId: `frame-${id}`,
    kind: 'recording_frame',
    recordingId,
    capturedAt,
    createdAt: capturedAt,
    monitor: 'primary',
    width: 1920,
    height: 1080,
    mimeType: 'image/jpeg',
    visualHash: '',
    byteSize: 2048
  };
}

describe('endpoint binding helpers', () => {
  test('formats employee binding with employee number and department', () => {
    const summary = bindingSummary({
      kind: 'employee',
      employee: {
        id: 'employee-1',
        brainidUserId: 'brainid-1',
        employeeNumber: 'E1001',
        name: '张三',
        department: '运营部'
      },
      room: null
    });
    expect(summary).toEqual({
      kind: 'employee',
      kindLabel: '员工',
      kindColor: 'default',
      primary: '张三',
      secondary: '工号 E1001 · 运营部'
    });
  });

  test('formats room binding with display name and platform fallback', () => {
    const withName = bindingSummary({
      kind: 'room',
      employee: null,
      room: {
        id: 'room-1',
        platform: 'douyin',
        platformRoomId: '123456',
        displayName: '官方直播间'
      }
    });
    expect(withName.primary).toBe('官方直播间');
    expect(withName.secondary).toBe('抖音 · 房间 123456');

    const withoutName = bindingSummary({
      kind: 'room',
      employee: null,
      room: {
        id: 'room-2',
        platform: 'douyin',
        platformRoomId: '654321',
        displayName: '  '
      }
    });
    expect(withoutName.primary).toBe('654321');
    expect(platformLabel('douyin')).toBe('抖音');
    expect(platformLabel('other')).toBe('other');
  });

  test('formats unbound binding', () => {
    expect(bindingSummary({ kind: 'unbound', employee: null, room: null })).toEqual({
      kind: 'unbound',
      kindLabel: '未绑定',
      kindColor: 'default',
      primary: '未绑定'
    });
  });

  test('formats employee options with name and employee number', () => {
    expect(employeeOptionLabel({ name: '张三', employeeNumber: 'E1001' })).toBe(
      '张三（E1001）'
    );
  });
});

describe('recording grouping', () => {
  test('groups frames by recording id, sorts frames ascending, and groups by latest time', () => {
    const groups = groupRecordingFrames([
      frame('a2', '2026-12-30T09:00:05Z', 'rec-a'),
      frame('a1', '2026-12-30T09:00:00Z', 'rec-a'),
      frame('b1', '2026-12-30T10:00:00Z', 'rec-b'),
      frame('u2', '2026-12-30T08:00:10Z', null),
      frame('u1', '2026-12-30T08:00:00Z', '')
    ]);
    expect(groups.map((group) => group.key)).toEqual(['rec-b', 'rec-a', UNGROUPED_RECORDING_KEY]);
    const recA = groups.find((group) => group.key === 'rec-a');
    expect(recA?.label).toBe('rec-a');
    expect(recA?.frames.map((item) => item.id)).toEqual(['a1', 'a2']);
    const ungrouped = groups.find((group) => group.key === UNGROUPED_RECORDING_KEY);
    expect(ungrouped?.label).toBe(UNGROUPED_RECORDING_LABEL);
    expect(ungrouped?.frames.map((item) => item.id)).toEqual(['u1', 'u2']);
  });

  test('returns an empty list for no frames', () => {
    expect(groupRecordingFrames([])).toEqual([]);
  });
});

describe('event and command display helpers', () => {
  test('maps event kinds and severity colors', () => {
    expect(eventKindLabel('dlp')).toBe('防泄密');
    expect(eventKindLabel('network')).toBe('上网');
    expect(eventKindLabel('system')).toBe('系统');
    expect(eventKindLabel('custom')).toBe('custom');
    expect(eventSeverityTag('info')).toEqual({ label: '信息', color: 'default' });
    expect(eventSeverityTag('warning')).toEqual({ label: '警告', color: 'gold' });
    expect(eventSeverityTag('high')).toEqual({ label: '高危', color: 'orange' });
    expect(eventSeverityTag('critical')).toEqual({ label: '严重', color: 'red' });
    expect(eventSeverityTag(null)).toEqual({ label: '未分级', color: 'default' });
  });

  test('maps command types, statuses, payloads, and results', () => {
    expect(commandTypeLabel('capture_snapshot')).toBe('旧版抓屏');
    expect(commandTypeLabel('message')).toBe('发送消息');
    expect(commandTypeLabel('start_recording')).toBe('开始录像');
    expect(commandTypeLabel('stop_recording')).toBe('停止录像');
    expect(commandTypeLabel('unknown')).toBe('unknown');
    expect(commandStatusLabel('pending')).toBe('待下发');
    expect(commandStatusLabel('delivered')).toBe('已下发');
    expect(commandStatusLabel('succeeded')).toBe('成功');
    expect(commandStatusLabel('failed')).toBe('失败');
    expect(commandStatusColor('pending')).toBe('default');
    expect(commandStatusColor('delivered')).toBe('processing');
    expect(commandStatusColor('succeeded')).toBe('success');
    expect(commandStatusColor('failed')).toBe('error');
    expect(commandMessageText({ text: '你好' })).toBe('你好');
    expect(commandMessageText({ text: '  ' })).toBe('—');
    expect(commandMessageText({})).toBe('—');
    expect(commandResultSummary({ ok: true })).toBe('{"ok":true}');
    expect(commandResultSummary({})).toBe('—');
    expect(commandResultSummary(null)).toBe('—');
  });
});

describe('list and byte formatting helpers', () => {
  test('splits comma and newline separated values and filters blanks', () => {
    expect(splitListInput('doc, docx\npdf，txt\n\n')).toEqual(['doc', 'docx', 'pdf', 'txt']);
    expect(splitListInput(undefined)).toEqual([]);
    expect(joinListInput(['doc', 'docx'])).toBe('doc\ndocx');
    expect(joinListInput([])).toBe('');
  });

  test('formats byte sizes', () => {
    expect(formatByteSize(undefined)).toBe('—');
    expect(formatByteSize(512)).toBe('512 B');
    expect(formatByteSize(2048)).toBe('2.0 KB');
    expect(formatByteSize(2 * 1024 * 1024)).toBe('2.00 MB');
  });
});
