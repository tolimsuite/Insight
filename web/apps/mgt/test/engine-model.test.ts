import { describe, expect, test } from 'bun:test';
import type { EngineConfigResponse } from '@insight/api-client';

import {
  createDefaultEngineConfigFormValues,
  engineConfigFormToValue,
  engineConfigSummary,
  engineConfigToFormValues,
  engineFormToRequest,
  formatEngineScope,
  scopeRequiresReference
} from '../src/modules/engines/model';

describe('engine config model', () => {
  test('builds requests with structured EngineConfig and enforces scope references', () => {
    const defaults = createDefaultEngineConfigFormValues();
    const built = engineFormToRequest({
      name: ' 全局 ',
      scopeKind: 'global',
      scopeRef: 'ignored',
      config: {
        ...defaults,
        kind: 'ffmpeg',
        protocol: 'flv',
        raw_mode: true,
        mesio: { ...defaults.mesio, channel_size: 128, dash_audio_language: 'zh-CN' },
        ffmpeg: {
          ...defaults.ffmpeg,
          extra_input_args: ['-re'],
          input_options: [{ key: 'rw_timeout', value: '5000000' }]
        },
        fix: { ...defaults.fix, enabled: false },
        drm: {
          ...defaults.drm,
          kind: 'static',
          static: {
            key_specs: ['0123456789abcdef0123456789abcdef'],
            key_file: ' /keys/cenc.keys '
          }
        },
        http: {
          ...defaults.http,
          headers: [{ key: 'Referer', value: 'https://live.douyin.com/' }],
          cookies: ' a=b ',
          proxy: '   ',
          params: [{ key: 'foo', value: 'bar' }],
          force_ipv4: true,
          timeout_secs: 0
        }
      }
    });
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value.name).toBe('全局');
      expect(built.value.scopeKind).toBe('global');
      expect(built.value.scopeRef).toBeNull();
      const config = built.value.config as Record<string, unknown>;
      expect(Object.keys(config).sort()).toEqual(
        [
          'cdn',
          'drm',
          'ffmpeg',
          'fix',
          'http',
          'kind',
          'mesio',
          'output',
          'protocol',
          'raw_mode',
          'split',
          'url_refresh'
        ].sort()
      );
      expect(config.kind).toBe('ffmpeg');
      expect(config.protocol).toBe('flv');
      expect(config.raw_mode).toBe(true);
      expect(config.mesio).toMatchObject({ channel_size: 128, dash_audio_language: 'zh-CN' });
      expect(config.ffmpeg).toMatchObject({
        input_options: { rw_timeout: '5000000' },
        extra_input_args: ['-re']
      });
      expect(config.fix).toMatchObject({ enabled: false });
      expect(config.drm).toEqual({
        kind: 'static',
        key_specs: ['0123456789abcdef0123456789abcdef'],
        key_file: '/keys/cenc.keys'
      });
      expect(config.http).toMatchObject({
        headers: { Referer: 'https://live.douyin.com/' },
        cookies: 'a=b',
        proxy: null,
        user_agent: null,
        params: [['foo', 'bar']],
        force_ipv4: true,
        force_ipv6: false,
        timeout_secs: 0
      });
    }

    const platformBuilt = engineFormToRequest({
      name: '抖音',
      scopeKind: 'platform',
      scopeRef: ' douyin ',
      config: defaults
    });
    expect(platformBuilt.ok).toBe(true);
    if (platformBuilt.ok) {
      expect(platformBuilt.value.scopeRef).toBe('douyin');
    }

    expect(
      engineFormToRequest({
        name: '房间',
        scopeKind: 'room',
        scopeRef: ' ',
        config: defaults
      }).ok
    ).toBe(false);
    expect(
      engineFormToRequest({
        name: '未知',
        scopeKind: 'other',
        config: defaults
      }).ok
    ).toBe(false);
    expect(
      engineFormToRequest({
        name: '',
        scopeKind: 'global',
        config: defaults
      }).ok
    ).toBe(false);
    expect(scopeRequiresReference('platform')).toBe(true);
    expect(scopeRequiresReference('direct_download')).toBe(false);
  });

  test('validates engine configuration sections', () => {
    const defaults = createDefaultEngineConfigFormValues();
    const build = (overrides: Partial<typeof defaults>) =>
      engineConfigFormToValue({ ...defaults, ...overrides });

    expect(build({})).toEqual({ ok: true, value: expect.any(Object) });
    expect(
      build({ http: { ...defaults.http, force_ipv4: true, force_ipv6: true } }).ok
    ).toBe(false);
    expect(
      build({
        http: {
          ...defaults.http,
          headers: [
            { key: 'X-Test', value: '1' },
            { key: 'x-test', value: '2' }
          ]
        }
      }).ok
    ).toBe(false);
    expect(
      build({ http: { ...defaults.http, params: [{ key: 'bad=key', value: '1' }] } }).ok
    ).toBe(false);
    expect(
      build({ mesio: { ...defaults.mesio, dash_include_video: false, dash_include_audio: false } }).ok
    ).toBe(false);
    expect(
      build({
        mesio: { ...defaults.mesio, retry_delay_base_ms: 1000, max_retry_delay_ms: 500 }
      }).ok
    ).toBe(false);
    expect(
      build({ ffmpeg: { ...defaults.ffmpeg, reconnect: true, reconnect_delay_secs: 0 } }).ok
    ).toBe(false);
    expect(
      build({
        fix: {
          ...defaults.fix,
          flv: { ...defaults.fix.flv, duplicate_tag_filtering: true, duplicate_window_tags: 0 }
        }
      }).ok
    ).toBe(false);
    expect(
      build({
        drm: {
          ...defaults.drm,
          kind: 'static',
          static: { key_specs: ['not-hex'], key_file: '' }
        }
      }).ok
    ).toBe(false);
    expect(
      build({
        drm: {
          ...defaults.drm,
          kind: 'http',
          http: { url: 'ftp://keys.example', headers: [], timeout_secs: 10 }
        }
      }).ok
    ).toBe(false);
    expect(build({ split: { ...defaults.split, max_duration_secs: 0 } }).ok).toBe(false);
    expect(build({ output: { ...defaults.output, template: '/absolute/{title}' } }).ok).toBe(false);
    expect(build({ output: { ...defaults.output, template: '' } }).ok).toBe(false);
  });

  test('round-trips a complete engine config through form values for all engine kinds', () => {
    for (const kind of ['mesio', 'ffmpeg'] as const) {
      const form = createDefaultEngineConfigFormValues();
      form.kind = kind;
      form.protocol = 'dash';
      form.raw_mode = true;
      form.mesio = {
        ...form.mesio,
        flv_media_stall_timeout_secs: null,
        dash_audio_language: 'zh-CN',
        hls_segment_retry_deadline_secs: null,
        max_retry_delay_ms: 20000
      };
      form.ffmpeg = {
        ...form.ffmpeg,
        input_options: [{ key: 'rw_timeout', value: '5000000' }],
        extra_input_args: ['-re'],
        reconnect: false
      };
      form.fix = {
        enabled: true,
        flv: {
          ...form.fix.flv,
          duplicate_tag_filtering: false,
          replay_offset_matching: true,
          repair_strategy: 'strict',
          sequence_header_change_mode: 'semantic_signature',
          continuity_mode: 'continuous'
        },
        hls: { ...form.fix.hls, segment_limiter: false },
        mp4: { ...form.fix.mp4, recover_truncated: true }
      };
      form.drm =
        kind === 'mesio'
          ? {
              ...form.drm,
              kind: 'static',
              static: {
                key_specs: ['0123456789abcdef0123456789abcdef'],
                key_file: '/keys'
              }
            }
          : {
              ...form.drm,
              kind: 'http',
              http: {
                url: 'https://keys.example/{kid}',
                headers: [{ key: 'Authorization', value: 'Bearer token' }],
                timeout_secs: 5
              }
            };
      form.cdn = {
        ...form.cdn,
        preferred_hosts: ['*.douyinvod.com'],
        blacklisted_hosts: ['bad.example.com'],
        compare_sources: true,
        candidate_urls: ['https://cdn2.example.com/live.flv'],
        max_sources: 4
      };
      form.url_refresh = {
        enabled: true,
        lead_secs: 120,
        retry_interval_secs: 30,
        max_attempts: 5
      };
      form.split = { ...form.split, max_duration_secs: 3600, max_file_size_bytes: 1024 };
      form.output = { ...form.output, template: '{platform}/{streamer}', sanitize: false };
      form.http = {
        ...form.http,
        headers: [{ key: 'Referer', value: 'https://live.douyin.com/' }],
        cookies: 'a=b',
        proxy: 'http://127.0.0.1:7890',
        user_agent: 'Insight/1.0',
        timeout_secs: 15,
        connect_timeout_secs: 5,
        read_timeout_secs: 20,
        follow_redirects: false,
        http_version: 'http1_only',
        params: [{ key: 'foo', value: 'bar' }],
        force_ipv4: true,
        force_ipv6: false
      };

      const value = engineConfigFormToValue(form);
      expect(value.ok).toBe(true);
      if (!value.ok) continue;
      const record: EngineConfigResponse = {
        id: 'engine-1',
        name: '直链',
        scopeKind: 'direct_download',
        scopeRef: '',
        config: value.value,
        createdAt: '2026-12-31T00:00:00Z',
        updatedAt: '2026-12-31T00:00:00Z'
      };
      const mapped = engineConfigToFormValues(record);
      const rebuilt = engineFormToRequest({ ...mapped, name: '直链', scopeKind: 'direct_download' });
      expect(rebuilt).toEqual({
        ok: true,
        value: {
          name: '直链',
          scopeKind: 'direct_download',
          scopeRef: null,
          config: value.value
        }
      });
    }
  });

  test('converts stored profiles into form values and summaries', () => {
    const record: EngineConfigResponse = {
      id: 'engine-1',
      name: '直链',
      scopeKind: 'direct_download',
      scopeRef: '',
      config: { kind: 'ffmpeg', protocol: 'flv', raw_mode: true },
      createdAt: '2026-12-31T00:00:00Z',
      updatedAt: '2026-12-31T00:00:00Z'
    };
    const values = engineConfigToFormValues(record);
    expect(values.name).toBe('直链');
    expect(values.scopeKind).toBe('direct_download');
    expect(values.config.kind).toBe('ffmpeg');
    expect(values.config.protocol).toBe('flv');
    expect(values.config.raw_mode).toBe(true);
    expect(values.config.mesio.channel_size).toBe(64);
    expect(values.config.http.connect_timeout_secs).toBe(30);
    expect(engineConfigSummary(record.config)).toBe('ffmpeg · flv · raw');
    expect(engineConfigSummary({})).toBe('—');
    expect(formatEngineScope('platform', 'douyin')).toBe('平台：douyin');
    expect(formatEngineScope('global', '')).toBe('全局');
    expect(engineConfigToFormValues().scopeKind).toBe('global');
    expect(engineConfigToFormValues().config.kind).toBe('mesio');
  });
});
