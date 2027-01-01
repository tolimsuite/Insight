// @ts-ignore bun test types are not part of the app tsconfig
import { describe, expect, test } from 'bun:test';
import type {
  ConfigPatchDto,
  PlatformAccountResponse,
  RecordingScheduleResponse,
  SavedProxyResponse
} from '@insight/api-client';

import { configPatchSummaryItems } from './model';

const accounts: PlatformAccountResponse[] = [
  {
    id: 'account-1',
    platform: 'douyin',
    name: '主账号',
    enabled: true,
    hasCookie: true,
    hasToken: false,
    hasRefreshToken: false,
    priority: 5,
    proxyRoute: 'inherit',
    usePurpose: { check: true, record: true, danmaku: true },
    createdAt: '2026-12-31T00:00:00Z',
    updatedAt: '2026-12-31T00:00:00Z'
  }
];

const schedules: RecordingScheduleResponse[] = [
  {
    id: 'schedule-1',
    name: '晚间时段',
    enabled: true,
    weeklyWindows: [],
    categories: [],
    createdAt: '2026-12-31T00:00:00Z',
    updatedAt: '2026-12-31T00:00:00Z'
  }
];

const proxies: SavedProxyResponse[] = [
  {
    id: 'proxy-1',
    name: '出口代理',
    scheme: 'http',
    host: '127.0.0.1',
    port: 8080,
    hasPassword: false,
    createdAt: '2026-12-31T00:00:00Z',
    updatedAt: '2026-12-31T00:00:00Z'
  }
];

describe('configPatchSummaryItems', () => {
  test('returns no chips for empty or missing config', () => {
    expect(configPatchSummaryItems({})).toEqual([]);
    expect(configPatchSummaryItems(undefined)).toEqual([]);
    expect(configPatchSummaryItems(null)).toEqual([]);
  });

  test('renders human-readable labels using lookup names', () => {
    const config: ConfigPatchDto = {
      recordingEnabled: true,
      downloadEngine: 'ffmpeg',
      outputFormat: 'mp4',
      maxSegmentDurationSecs: 0,
      maxSegmentSizeBytes: 1024,
      outputDirectory: '/data/recordings',
      recordDanmaku: false,
      danmakuOutput: 'ass',
      pollIntervalSecs: 30,
      concurrency: {
        maxConcurrentDownloads: 4,
        maxConcurrentPostprocessors: 2,
        platformLimits: { douyin: 2 }
      },
      scheduleId: 'schedule-1',
      proxyRoute: { saved: 'proxy-1' },
      accountSelection: { mode: 'fixed', accountId: 'account-1' },
      notificationsEnabled: true,
      engineOverrides: { mesio: { buffer_size: 131072 }, ffmpeg: { timeout_secs: 30 } },
      platformOptions: { douyin: 'hd', quality: 3 }
    };

    expect(configPatchSummaryItems(config, { accounts, schedules, proxies })).toEqual([
      { key: 'recordingEnabled', label: '启用录制', value: '开启' },
      { key: 'downloadEngine', label: '下载引擎', value: 'FFmpeg（内置）' },
      { key: 'outputFormat', label: '输出格式', value: 'MP4' },
      { key: 'maxSegmentDurationSecs', label: '最大分片时长', value: '不限制' },
      { key: 'maxSegmentSizeBytes', label: '最大分片大小', value: '1024 字节' },
      { key: 'outputDirectory', label: '输出目录', value: '/data/recordings' },
      { key: 'recordDanmaku', label: '启用弹幕采集', value: '关闭' },
      { key: 'danmakuOutput', label: '弹幕输出格式', value: 'ASS 字幕' },
      { key: 'pollIntervalSecs', label: '轮询间隔', value: '30 秒' },
      { key: 'concurrency.maxConcurrentDownloads', label: '最大并发下载数', value: '4' },
      { key: 'concurrency.maxConcurrentPostprocessors', label: '最大并发后处理数', value: '2' },
      { key: 'concurrency.platformLimits.douyin', label: '抖音并发限制', value: '2' },
      { key: 'scheduleId', label: '录制时段', value: '晚间时段' },
      { key: 'proxyRoute', label: '代理路由', value: '代理：出口代理' },
      { key: 'accountSelection', label: '账号策略', value: '固定账号：主账号' },
      { key: 'notificationsEnabled', label: '启用通知', value: '开启' },
      { key: 'engineOverrides', label: '引擎覆盖', value: 'Mesio、FFmpeg' },
      { key: 'platformOptions', label: '平台选项', value: 'douyin、quality' }
    ]);
  });

  test('summarizes pool selection and fallback ids without lookup entries', () => {
    const items = configPatchSummaryItems({
      accountSelection: {
        mode: 'pool',
        accountIds: ['account-1', 'account-2'],
        policy: 'round_robin'
      },
      scheduleId: 'missing-schedule',
      proxyRoute: { saved: 'missing-proxy' }
    });
    expect(items).toEqual([
      { key: 'scheduleId', label: '录制时段', value: 'missing-schedule' },
      { key: 'proxyRoute', label: '代理路由', value: '已保存代理 missing-proxy' },
      {
        key: 'accountSelection',
        label: '账号策略',
        value: '账号池：2 个账号（轮询）'
      }
    ]);
  });
});
