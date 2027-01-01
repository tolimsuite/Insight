import { describe, expect, test } from 'bun:test';
import type { ConfigPatchDto, PlatformAccountResponse } from '@insight/api-client';

import {
  accountFormToRequest,
  accountSelectionFromForm,
  accountToFormValues,
  configPatchFormToRequest,
  configPatchToFormValues,
  formatWeeklyWindows,
  proxyFormToRequest,
  proxyRouteFromForm,
  proxyRouteToFormValue,
  scheduleFormToRequest,
  templateFormToRequest
} from '../src/modules/config/model';

describe('proxy route model', () => {
  test('converts between API values and form values', () => {
    expect(proxyRouteToFormValue('inherit')).toEqual({ mode: 'inherit' });
    expect(proxyRouteToFormValue('system')).toEqual({ mode: 'system' });
    expect(proxyRouteToFormValue({ saved: 'proxy-1' })).toEqual({
      mode: 'saved',
      savedId: 'proxy-1'
    });
    expect(proxyRouteToFormValue(undefined)).toEqual({});
  });

  test('requires a saved proxy identifier for saved routes', () => {
    expect(proxyRouteFromForm('saved', ' proxy-1 ')).toEqual({
      ok: true,
      value: { saved: 'proxy-1' }
    });
    expect(proxyRouteFromForm('saved', '  ').ok).toBe(false);
    expect(proxyRouteFromForm('direct')).toEqual({ ok: true, value: 'direct' });
  });
});

describe('config patch form model', () => {
  const config: ConfigPatchDto = {
    recordingEnabled: true,
    downloadEngine: 'ffmpeg',
    outputFormat: 'mp4',
    maxSegmentDurationSecs: 60,
    maxSegmentSizeBytes: 1024,
    minSegmentSizeBytes: 128,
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
    engineOverrides: {
      mesio: { fix_flv: false, buffer_size: 131072, custom_flag: true },
      ffmpeg: {
        timeout_secs: 45,
        graceful_stop_timeout_secs: 30,
        input_args: ['-re'],
        output_args: ['-c copy'],
        user_agent: 'Insight/1.0',
        extra_option: 'keep'
      },
      top_level_extra: { a: 1 }
    },
    platformOptions: {
      douyin: 'hd',
      quality: 3,
      fallback: false,
      cleared: null,
      complex: { nested: [1, 2] }
    }
  };

  test('round-trips a complete config patch through structured form values', () => {
    const values = configPatchToFormValues(config);
    expect(values.recordingEnabled).toBe('true');
    expect(values.recordDanmaku).toBe('false');
    expect(values.proxyRouteMode).toBe('saved');
    expect(values.proxyRouteSavedId).toBe('proxy-1');
    expect(values.accountSelection).toEqual({
      mode: 'fixed',
      accountId: 'account-1',
      purposes: ['check', 'record', 'danmaku']
    });
    expect(values.platformLimits).toEqual([{ platform: 'douyin', limit: 2 }]);
    expect(values.engineOverrides).toEqual({
      mesio: {
        bufferSize: 131072,
        fixFlv: 'false',
        fixHls: undefined,
        fixDash: undefined
      },
      ffmpeg: {
        binaryPath: undefined,
        inputArgs: ['-re'],
        outputArgs: ['-c copy'],
        timeoutSecs: 45,
        gracefulStopTimeoutSecs: 30,
        userAgent: 'Insight/1.0'
      }
    });
    expect(values.engineOverridesPreserved).toEqual({
      root: { top_level_extra: { a: 1 } },
      mesio: { custom_flag: true },
      ffmpeg: { extra_option: 'keep' }
    });
    expect(values.platformOptions).toEqual([
      { key: 'douyin', valueType: 'string', value: 'hd' },
      { key: 'quality', valueType: 'number', value: 3 },
      { key: 'fallback', valueType: 'boolean', value: false },
      { key: 'cleared', valueType: 'null', value: null }
    ]);
    expect(values.platformOptionsExtra).toEqual({ complex: { nested: [1, 2] } });

    const built = configPatchFormToRequest(values);
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value).toEqual(config);
    }
  });

  test('omits unset fields and validates structured platform limits/options', () => {
    expect(configPatchFormToRequest({})).toEqual({ ok: true, value: {} });

    expect(
      configPatchFormToRequest({ platformLimits: [{ platform: 'douyin', limit: 0 }] }).ok
    ).toBe(false);
    expect(
      configPatchFormToRequest({ platformLimits: [{ platform: 'douyin', limit: 2.5 }] }).ok
    ).toBe(false);
    expect(
      configPatchFormToRequest({ platformLimits: [{ platform: 'douyin', limit: 1 }, { platform: 'douyin', limit: 2 }] }).ok
    ).toBe(false);
    expect(
      configPatchFormToRequest({
        platformLimits: [{ platform: '', limit: null }],
        platformOptions: [{ key: '', valueType: 'string', value: '' }]
      })
    ).toEqual({ ok: true, value: {} });
    expect(
      configPatchFormToRequest({
        platformOptions: [{ key: 'level', valueType: 'number', value: '3' }]
      })
    ).toEqual({ ok: true, value: { platformOptions: { level: 3 } } });
    expect(
      configPatchFormToRequest({
        platformOptions: [{ key: 'bad', valueType: 'number', value: 'x' }]
      }).ok
    ).toBe(false);
    expect(
      configPatchFormToRequest({
        platformOptions: [{ key: 'flag', valueType: 'boolean', value: true }]
      })
    ).toEqual({ ok: true, value: { platformOptions: { flag: true } } });
    expect(
      configPatchFormToRequest({
        platformOptions: [{ key: 'cleared', valueType: 'null', value: null }]
      })
    ).toEqual({ ok: true, value: { platformOptions: { cleared: null } } });
  });

  test('converts account selection policies', () => {
    expect(
      accountSelectionFromForm({ mode: 'inherit' })
    ).toEqual({ ok: true, value: { mode: 'inherit' } });
    expect(accountSelectionFromForm({ mode: 'none' })).toEqual({
      ok: true,
      value: { mode: 'none' }
    });
    expect(accountSelectionFromForm({ mode: 'fixed' }).ok).toBe(false);
    expect(
      accountSelectionFromForm({
        mode: 'fixed',
        accountId: ' a1 ',
        purposes: ['check']
      })
    ).toEqual({
      ok: true,
      value: {
        mode: 'fixed',
        accountId: 'a1',
        purpose: { check: true, record: false, danmaku: false }
      }
    });
    expect(accountSelectionFromForm({ mode: 'pool', accountIds: [] }).ok).toBe(false);
    expect(
      accountSelectionFromForm({
        mode: 'pool',
        accountIds: ['a1', 'a1']
      }).ok
    ).toBe(false);
    expect(
      accountSelectionFromForm({
        mode: 'pool',
        accountIds: ['a1', 'a2'],
        policy: 'fixed'
      }).ok
    ).toBe(false);
    expect(
      accountSelectionFromForm({
        mode: 'pool',
        accountIds: ['a1'],
        policy: 'round_robin',
        maxAttempts: 11
      }).ok
    ).toBe(false);

    const pool = configPatchFormToRequest({
      accountSelection: {
        mode: 'pool',
        accountIds: ['a1', 'a2'],
        policy: 'prefer_ordered',
        failover: true,
        maxAttempts: 3,
        anonymousFallback: true,
        purposes: ['check', 'danmaku']
      }
    });
    expect(pool).toEqual({
      ok: true,
      value: {
        accountSelection: {
          mode: 'pool',
          accountIds: ['a1', 'a2'],
          policy: 'prefer_ordered',
          failover: true,
          maxAttempts: 3,
          anonymousFallback: true,
          purpose: { check: true, record: false, danmaku: true }
        }
      }
    });
  });

  test('converts and validates engine overrides', () => {
    const built = configPatchFormToRequest({
      engineOverrides: {
        mesio: {
          bufferSize: 131072,
          fixFlv: 'true',
          fixHls: 'false',
          fixDash: 'true'
        },
        ffmpeg: {
          binaryPath: ' /usr/bin/ffmpeg ',
          timeoutSecs: 30,
          gracefulStopTimeoutSecs: 60,
          userAgent: 'UA',
          inputArgs: ['-re', ' '],
          outputArgs: ['-c copy']
        }
      },
      engineOverridesPreserved: {
        root: { custom: 'root' },
        mesio: { custom_mesio: 1 },
        ffmpeg: { custom_ffmpeg: true }
      }
    });
    expect(built).toEqual({
      ok: true,
      value: {
        engineOverrides: {
          custom: 'root',
          mesio: {
            custom_mesio: 1,
            buffer_size: 131072,
            fix_flv: true,
            fix_hls: false,
            fix_dash: true
          },
          ffmpeg: {
            custom_ffmpeg: true,
            binary_path: '/usr/bin/ffmpeg',
            timeout_secs: 30,
            graceful_stop_timeout_secs: 60,
            user_agent: 'UA',
            input_args: ['-re'],
            output_args: ['-c copy']
          }
        }
      }
    });
    expect(
      configPatchFormToRequest({ engineOverrides: { mesio: { bufferSize: 10 } } }).ok
    ).toBe(false);
    expect(
      configPatchFormToRequest({ engineOverrides: { ffmpeg: { timeoutSecs: 0 } } }).ok
    ).toBe(false);
  });

  test('maps account pool policies back to form values with defaults', () => {
    const values = configPatchToFormValues({
      accountSelection: { mode: 'pool', accountIds: ['a1'] }
    });
    expect(values.accountSelection).toEqual({
      mode: 'pool',
      accountIds: ['a1'],
      policy: 'prefer_ordered',
      failover: true,
      maxAttempts: 3,
      anonymousFallback: false,
      purposes: ['check', 'record', 'danmaku']
    });
  });
});

describe('template, schedule, proxy and account form models', () => {
  test('builds template request with trimmed fields and null platform', () => {
    const built = templateFormToRequest({ name: '  模板 A ', platform: ' ', pollIntervalSecs: 15 });
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value).toEqual({
        name: '模板 A',
        platform: null,
        config: { pollIntervalSecs: 15 }
      });
    }
    expect(templateFormToRequest({ name: '   ' }).ok).toBe(false);
  });

  test('builds schedule request and formats weekly windows', () => {
    const request = scheduleFormToRequest({
      name: ' 晚间 ',
      enabled: true,
      weeklyWindows: [
        {
          daysOfWeek: ['monday', 'tuesday'],
          startTime: ' 20:00 ',
          endTime: ' 23:30 ',
          timezone: ' Asia/Shanghai '
        }
      ],
      cronExpression: ' 0 0 4 * * * ',
      cronTimezone: ' ',
      categories: ['gaming']
    });
    expect(request).toEqual({
      name: '晚间',
      enabled: true,
      weeklyWindows: [
        {
          daysOfWeek: ['monday', 'tuesday'],
          startTime: '20:00',
          endTime: '23:30',
          timezone: 'Asia/Shanghai'
        }
      ],
      cronExpression: '0 0 4 * * *',
      cronTimezone: null,
      categories: ['gaming']
    });
    expect(formatWeeklyWindows([])).toBe('不限时段');
    expect(
      formatWeeklyWindows([
        {
          daysOfWeek: ['friday'],
          startTime: '09:00',
          endTime: '18:00',
          timezone: 'UTC'
        }
      ])
    ).toBe('周五 09:00–18:00（UTC）');
  });

  test('omits blank proxy passwords so updates keep stored secrets', () => {
    expect(
      proxyFormToRequest({
        name: ' 出口 ',
        scheme: 'socks5',
        host: ' 127.0.0.1 ',
        port: 1080,
        username: ' user ',
        password: '   '
      })
    ).toEqual({
      name: '出口',
      scheme: 'socks5',
      host: '127.0.0.1',
      port: 1080,
      username: 'user',
      password: undefined
    });
    expect(
      proxyFormToRequest({
        name: '出口',
        scheme: 'http',
        host: '127.0.0.1',
        port: 8080,
        username: 'user',
        password: ' secret '
      }).password
    ).toBe('secret');
  });

  test('builds account request without blank secrets and validates saved proxy', () => {
    const account: PlatformAccountResponse = {
      id: 'account-1',
      platform: 'douyin',
      name: '主账号',
      enabled: true,
      hasCookie: true,
      hasToken: false,
      hasRefreshToken: false,
      priority: 5,
      proxyRoute: { saved: 'proxy-1' },
      usePurpose: { check: true, record: false, danmaku: true },
      createdAt: '2026-12-31T00:00:00Z',
      updatedAt: '2026-12-31T00:00:00Z'
    };
    const values = accountToFormValues(account);
    expect(values.proxyRouteMode).toBe('saved');
    expect(values.proxyRouteSavedId).toBe('proxy-1');
    expect(values.usePurposeRecord).toBe(false);
    expect(values.cookie).toBe('');

    const built = accountFormToRequest({ ...values, name: ' 主账号 ', cookie: '  ', token: ' tok ' });
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value).toEqual({
        platform: 'douyin',
        name: '主账号',
        enabled: true,
        priority: 5,
        proxyRoute: { saved: 'proxy-1' },
        usePurpose: { check: true, record: false, danmaku: true },
        token: 'tok'
      });
      expect('cookie' in built.value).toBe(false);
    }

    const invalid = accountFormToRequest({
      ...values,
      proxyRouteMode: 'saved',
      proxyRouteSavedId: ''
    });
    expect(invalid.ok).toBe(false);
  });
});
