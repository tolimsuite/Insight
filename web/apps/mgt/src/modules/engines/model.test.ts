// @ts-ignore bun test types are not part of the app tsconfig
import { describe, expect, test } from 'bun:test';

import { engineConfigSummaryItems } from './model';

describe('engineConfigSummaryItems', () => {
  test('returns no chips for invalid config', () => {
    expect(engineConfigSummaryItems(undefined)).toEqual([]);
    expect(engineConfigSummaryItems(null)).toEqual([]);
    expect(engineConfigSummaryItems({})).toEqual([]);
  });

  test('renders human-readable engine chips', () => {
    expect(
      engineConfigSummaryItems({
        kind: 'ffmpeg',
        protocol: 'flv',
        raw_mode: true,
        fix: { enabled: false },
        drm: { kind: 'static' },
        split: { enabled: true }
      })
    ).toEqual([
      '引擎：FFmpeg',
      '协议：HTTP-FLV',
      '原始模式',
      '修复管线：关闭',
      'DRM：静态密钥',
      '分片：开启'
    ]);
  });

  test('extends engine chips independently and keeps raw mode hidden when false', () => {
    expect(
      engineConfigSummaryItems({
        kind: 'mesio',
        protocol: 'dash',
        raw_mode: false,
        fix: { enabled: true },
        drm: { kind: 'http' },
        split: { enabled: false }
      })
    ).toEqual([
      '引擎：Mesio',
      '协议：MPEG-DASH',
      '修复管线：开启',
      'DRM：HTTP 密钥服务',
      '分片：关闭'
    ]);
    expect(engineConfigSummaryItems({ kind: 'unknown', protocol: 'rtmp' })).toEqual([
      '引擎：unknown',
      '协议：rtmp'
    ]);
  });
});
