import { describe, expect, test } from 'bun:test';

import {
  canCancelDownload,
  canRetryDownload,
  directDownloadFormToRequest,
  downloadJobUrl,
  downloadStatusTag,
  hasActiveDownloads,
  summarizeDownloadProgress
} from '../src/modules/downloads/model';

describe('direct download form model', () => {
  test('builds a create request with structured headers and normalized options', () => {
    const built = directDownloadFormToRequest({
      url: ' https://example.com/live.m3u8 ',
      protocol: 'hls',
      engine: 'mesio',
      alternateUrls: ' https://cdn2.example.com/live.m3u8 \n\n',
      refreshUrl: ' ',
      streamer: ' 主播 ',
      title: '标题',
      platform: 'douyin',
      template: '',
      outputTemplate: '{platform}/{streamer}',
      headers: [
        { key: ' Referer ', value: 'https://live.douyin.com/' },
        { key: 'User-Agent', value: 'Mozilla/5.0' },
        { key: ' ', value: '' }
      ],
      cookies: ' a=b ',
      proxy: '',
      maxRetries: 3,
      rawMode: 'true'
    });
    expect(built).toEqual({
      ok: true,
      value: {
        url: 'https://example.com/live.m3u8',
        protocol: 'hls',
        engine: 'mesio',
        alternateUrls: ['https://cdn2.example.com/live.m3u8'],
        refreshUrl: null,
        streamer: '主播',
        title: '标题',
        platform: 'douyin',
        template: null,
        outputTemplate: '{platform}/{streamer}',
        headers: {
          Referer: 'https://live.douyin.com/',
          'User-Agent': 'Mozilla/5.0'
        },
        cookies: 'a=b',
        proxy: null,
        maxRetries: 3,
        rawMode: true
      }
    });
  });

  test('defaults optional fields and validates headers and retries', () => {
    const defaults = directDownloadFormToRequest({ url: 'https://example.com/a.flv' });
    expect(defaults.ok).toBe(true);
    if (defaults.ok) {
      expect(defaults.value.headers).toEqual({});
      expect(defaults.value.alternateUrls).toEqual([]);
      expect(defaults.value.maxRetries).toBe(2);
      expect(defaults.value.protocol).toBeNull();
      expect(defaults.value.engine).toBeNull();
      expect(defaults.value.rawMode).toBeNull();
    }

    expect(directDownloadFormToRequest({ url: ' ' }).ok).toBe(false);
    expect(
      directDownloadFormToRequest({
        url: 'https://example.com/a',
        headers: [{ key: '', value: 'value' }]
      }).ok
    ).toBe(false);
    expect(
      directDownloadFormToRequest({
        url: 'https://example.com/a',
        headers: [
          { key: 'X-Test', value: '1' },
          { key: 'x-test', value: '2' }
        ]
      }).ok
    ).toBe(false);
    expect(
      directDownloadFormToRequest({
        url: 'https://example.com/a',
        headers: [{ key: 'X-Test', value: 'bad\nvalue' }]
      }).ok
    ).toBe(false);
    expect(
      directDownloadFormToRequest({ url: 'https://example.com/a', maxRetries: 101 }).ok
    ).toBe(false);
  });

  test('summarizes snake_case progress snapshots', () => {
    expect(
      summarizeDownloadProgress({
        bytes_downloaded: 1024,
        total_bytes: 4096,
        segments_completed: 2,
        segments_total: 4,
        bytes_per_second: 2048
      })
    ).toEqual({
      percent: 25,
      text: '1.00 KB / 4.00 KB · 2/4 分段 · 2.00 KB/s'
    });
    expect(
      summarizeDownloadProgress({ segments_completed: 1, segments_total: 4 })
    ).toEqual({ percent: 25, text: '1/4 分段' });
    expect(summarizeDownloadProgress({})).toEqual({ percent: undefined, text: '—' });
    expect(summarizeDownloadProgress(undefined)).toEqual({ text: '—' });
  });

  test('handles status transitions and request URL extraction', () => {
    expect(downloadStatusTag('running')).toEqual({ label: '下载中', color: 'processing' });
    expect(canCancelDownload('queued')).toBe(true);
    expect(canCancelDownload('failed')).toBe(false);
    expect(canRetryDownload('completed')).toBe(true);
    expect(
      hasActiveDownloads([
        { status: 'failed' } as never,
        { status: 'probing' } as never
      ])
    ).toBe(true);
    expect(downloadJobUrl({ url: 'https://example.com/a.flv' })).toBe(
      'https://example.com/a.flv'
    );
    expect(downloadJobUrl({})).toBeUndefined();
  });
});
