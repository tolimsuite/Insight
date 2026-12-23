import { describe, expect, it } from 'vitest';

import {
  formatDurationSeconds,
  formatLiveClock,
  formatRelativeTime,
  formatViewerCount,
  getApiErrorMessage,
  isApiErrorCode
} from '../src';

describe('format helpers', () => {
  it('formats short and long durations', () => {
    expect(formatDurationSeconds(45)).toBe('45 秒');
    expect(formatDurationSeconds(125)).toBe('2 分 5 秒');
    expect(formatDurationSeconds(3720)).toBe('1 小时 2 分');
    expect(formatDurationSeconds(undefined)).toBe('—');
  });

  it('formats a seconds-inclusive live clock that ticks with a supplied time', () => {
    const start = '2026-12-23T10:00:00Z';
    expect(formatLiveClock(start, Date.parse('2026-12-23T10:00:45Z'))).toBe('00:00:45');
    expect(formatLiveClock(start, Date.parse('2026-12-23T12:02:05Z'))).toBe('02:02:05');
    expect(formatLiveClock(undefined, Date.now())).toBe('—');
    expect(formatLiveClock('not-a-date', Date.now())).toBe('—');
  });

  it('formats relative times against a fixed clock', () => {
    const now = Date.UTC(2026, 11, 23, 12, 0, 0);
    expect(formatRelativeTime('2026-12-23T11:59:55Z', now)).toBe('刚刚');
    expect(formatRelativeTime('2026-12-23T11:55:00Z', now)).toBe('5 分钟前');
    expect(formatRelativeTime('2026-12-23T10:00:00Z', now)).toBe('2 小时前');
    expect(formatRelativeTime(null, now)).toBe('—');
  });

  it('formats viewer counts without dropping zero', () => {
    expect(formatViewerCount(0)).toBe('0');
    expect(formatViewerCount(12345)).toBe('12,345');
    expect(formatViewerCount(null)).toBe('—');
  });
});

describe('API error helpers', () => {
  it('prefers problem details and falls back to the title', () => {
    const detail = { response: { data: { detail: '房间不存在', title: 'Room not found', code: 'ROOM_NOT_FOUND' }, status: 404 } };
    expect(getApiErrorMessage(detail)).toBe('房间不存在');
    expect(getApiErrorMessage({ response: { data: { title: 'Room not found' }, status: 404 } })).toBe('Room not found');
    expect(getApiErrorMessage(new Error('network down'))).toBe('network down');
    expect(getApiErrorMessage('unknown')).toBe('请求失败，请稍后重试。');
  });

  it('matches the stable problem code', () => {
    expect(isApiErrorCode({ response: { data: { code: 'HOST_LIVE_DISABLED' } } }, 'HOST_LIVE_DISABLED')).toBe(true);
    expect(isApiErrorCode({ response: { data: { code: 'X' } } }, 'Y')).toBe(false);
  });
});
