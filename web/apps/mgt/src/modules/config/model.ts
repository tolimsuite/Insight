import type {
  AccountPurposeDto,
  AccountSelectionPolicyDto,
  ConfigPatchDto,
  ConfigTemplateResponse,
  DanmakuOutputFormatDto,
  OutputFormatDto,
  PlatformAccountRequest,
  PlatformAccountResponse,
  ProxyRouteDto,
  ProxySchemeDto,
  RecordingEngineDto,
  RecordingScheduleRequest,
  RecordingScheduleResponse,
  SavedProxyRequest,
  SavedProxyResponse,
  WeeklyWindowDto,
  WeekdayDto
} from '@insight/api-client';

import { isJsonObject } from '@/utils/json';
import type { JsonBuildResult } from '@/utils/json';
import { platformLabel } from '@/utils/platforms';

export const RECORDING_ENGINE_OPTIONS: { label: string; value: RecordingEngineDto }[] = [
  { label: 'Mesio（内置）', value: 'mesio' },
  { label: 'FFmpeg（内置）', value: 'ffmpeg' }
];

export const OUTPUT_FORMAT_OPTIONS: { label: string; value: OutputFormatDto }[] = [
  { label: 'FLV', value: 'flv' },
  { label: 'MP4', value: 'mp4' },
  { label: 'MPEG-TS', value: 'ts' }
];

export const DANMAKU_OUTPUT_OPTIONS: { label: string; value: DanmakuOutputFormatDto }[] = [
  { label: 'JSON Lines', value: 'json' },
  { label: 'XML', value: 'xml' },
  { label: 'ASS 字幕', value: 'ass' }
];

export const PROXY_SCHEME_OPTIONS: { label: string; value: ProxySchemeDto }[] = [
  { label: 'HTTP', value: 'http' },
  { label: 'HTTPS', value: 'https' },
  { label: 'SOCKS5', value: 'socks5' },
  { label: 'SOCKS5H（远程 DNS）', value: 'socks5h' }
];

export const PROXY_ROUTE_MODE_OPTIONS: { label: string; value: ProxyRouteMode }[] = [
  { label: '继承下层配置', value: 'inherit' },
  { label: '直连（忽略环境代理）', value: 'direct' },
  { label: '使用系统环境代理', value: 'system' },
  { label: '使用已保存代理', value: 'saved' }
];

export const ACCOUNT_SELECTION_MODE_OPTIONS = [
  { label: '继承下层配置', value: 'inherit' },
  { label: '不使用账号', value: 'none' },
  { label: '固定账号', value: 'fixed' },
  { label: '账号池', value: 'pool' }
] as const;

export const ACCOUNT_SELECTION_POLICY_OPTIONS = [
  { label: '固定首个', value: 'fixed' },
  { label: '优先高优先级', value: 'prefer_ordered' },
  { label: '轮询', value: 'round_robin' }
] as const;

export const WEEKDAY_OPTIONS: { label: string; value: WeekdayDto }[] = [
  { label: '周一', value: 'monday' },
  { label: '周二', value: 'tuesday' },
  { label: '周三', value: 'wednesday' },
  { label: '周四', value: 'thursday' },
  { label: '周五', value: 'friday' },
  { label: '周六', value: 'saturday' },
  { label: '周日', value: 'sunday' }
];

export type ProxyRouteMode = 'inherit' | 'direct' | 'system' | 'saved';

export interface ProxyRouteFormValue {
  mode?: ProxyRouteMode;
  savedId?: string;
}

export function proxyRouteToFormValue(value: ProxyRouteDto | null | undefined): ProxyRouteFormValue {
  if (typeof value === 'string') {
    if (value === 'inherit' || value === 'direct' || value === 'system') {
      return { mode: value };
    }
    return {};
  }
  if (isJsonObject(value) && typeof value.saved === 'string') {
    return { mode: 'saved', savedId: value.saved };
  }
  return {};
}

export function proxyRouteLabel(
  value: ProxyRouteDto | null | undefined,
  proxies: SavedProxyResponse[] = []
): string {
  if (typeof value === 'string') {
    const option = PROXY_ROUTE_MODE_OPTIONS.find((item) => item.value === value);
    return option?.label ?? value;
  }
  if (isJsonObject(value) && typeof value.saved === 'string') {
    const proxy = proxies.find((item) => item.id === value.saved);
    return proxy ? `代理：${proxy.name}` : `已保存代理 ${value.saved}`;
  }
  return '—';
}

export function proxyRouteFromForm(
  mode: ProxyRouteMode,
  savedId?: string | null
): { ok: true; value: ProxyRouteDto } | { ok: false; error: string } {
  if (mode === 'saved') {
    const id = (savedId ?? '').trim();
    if (!id) {
      return { ok: false, error: '选择“使用已保存代理”时必须选择一个代理' };
    }
    return { ok: true, value: { saved: id } };
  }
  return { ok: true, value: mode };
}

export type TriState = 'true' | 'false';

export type AccountSelectionMode = 'inherit' | 'none' | 'fixed' | 'pool';
export type AccountPoolPolicy = 'fixed' | 'prefer_ordered' | 'round_robin';
export type AccountPurposeKey = 'check' | 'record' | 'danmaku';

export const ACCOUNT_PURPOSE_OPTIONS: { label: string; value: AccountPurposeKey }[] = [
  { label: '开播检查 / 流地址', value: 'check' },
  { label: '录制与回放', value: 'record' },
  { label: '弹幕采集', value: 'danmaku' }
];

const ACCOUNT_PURPOSE_KEYS: AccountPurposeKey[] = ['check', 'record', 'danmaku'];

export interface AccountSelectionFormValues {
  mode?: AccountSelectionMode;
  accountId?: string;
  accountIds?: string[];
  policy?: AccountPoolPolicy;
  failover?: boolean;
  maxAttempts?: number | null;
  anonymousFallback?: boolean;
  purposes?: AccountPurposeKey[];
}

export interface EngineOverridesFormValues {
  mesio?: {
    bufferSize?: number | null;
    fixFlv?: TriState;
    fixHls?: TriState;
    fixDash?: TriState;
  };
  ffmpeg?: {
    binaryPath?: string;
    inputArgs?: string[];
    outputArgs?: string[];
    timeoutSecs?: number | null;
    gracefulStopTimeoutSecs?: number | null;
    userAgent?: string;
  };
}

export interface EngineOverridesPreservedValues {
  root?: Record<string, unknown>;
  mesio?: Record<string, unknown>;
  ffmpeg?: Record<string, unknown>;
}

export interface PlatformLimitFormRow {
  platform?: string;
  limit?: number | null;
}

export type PlatformOptionValueType = 'string' | 'number' | 'boolean' | 'null';

export interface PlatformOptionFormRow {
  key?: string;
  valueType?: PlatformOptionValueType;
  value?: string | number | boolean | null;
}

export interface ConfigSummaryLookup {
  accounts?: PlatformAccountResponse[];
  schedules?: RecordingScheduleResponse[];
  proxies?: SavedProxyResponse[];
}

export interface ConfigSummaryItem {
  key: string;
  label: string;
  value: string;
}

function optionLabel<T extends string>(
  options: { label: string; value: T }[],
  value: T | null | undefined
): string | undefined {
  if (value === undefined || value === null) {
    return undefined;
  }
  return options.find((option) => option.value === value)?.label ?? value;
}

function enabledSummary(value: boolean | null | undefined): string | undefined {
  if (typeof value !== 'boolean') {
    return undefined;
  }
  return value ? '开启' : '关闭';
}

function limitSummary(value: number | null | undefined, unit: string): string | undefined {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return undefined;
  }
  return value === 0 ? '不限制' : `${value} ${unit}`;
}

function accountSelectionSummary(
  value: ConfigPatchDto['accountSelection'],
  accounts: PlatformAccountResponse[] = []
): string | undefined {
  if (!value || !isJsonObject(value)) {
    return undefined;
  }
  const mode = value.mode;
  if (mode === 'inherit') {
    return '继承下层';
  }
  if (mode === 'none') {
    return '不使用账号';
  }
  if (mode === 'fixed') {
    const accountId = typeof value.accountId === 'string' ? value.accountId : '';
    const account = accounts.find((item) => item.id === accountId);
    return `固定账号：${account?.name ?? (accountId || '未选择')}`;
  }
  if (mode === 'pool') {
    const accountIds = Array.isArray(value.accountIds) ? value.accountIds : [];
    const policy = typeof value.policy === 'string' ? value.policy : undefined;
    const policyLabel =
      ACCOUNT_SELECTION_POLICY_OPTIONS.find((option) => option.value === policy)?.label ?? policy;
    return `账号池：${accountIds.length} 个账号${policyLabel ? `（${policyLabel}）` : ''}`;
  }
  return typeof mode === 'string' ? mode : undefined;
}

function engineOverridesSummary(value: ConfigPatchDto['engineOverrides']): string | undefined {
  if (!isJsonObject(value)) {
    return undefined;
  }
  const parts: string[] = [];
  if (isJsonObject(value.mesio)) {
    parts.push('Mesio');
  }
  if (isJsonObject(value.ffmpeg)) {
    parts.push('FFmpeg');
  }
  if (parts.length === 0) {
    return Object.keys(value).length > 0 ? '已配置' : undefined;
  }
  return parts.join('、');
}

function platformOptionsSummary(value: ConfigPatchDto['platformOptions']): string | undefined {
  if (!isJsonObject(value)) {
    return undefined;
  }
  const keys = Object.keys(value);
  return keys.length > 0 ? keys.join('、') : undefined;
}

/** Build human-readable chips for a configuration patch without exposing raw JSON. */
export function configPatchSummaryItems(
  config: ConfigPatchDto | null | undefined,
  lookup: ConfigSummaryLookup = {}
): ConfigSummaryItem[] {
  if (!config) {
    return [];
  }
  const items: ConfigSummaryItem[] = [];
  const push = (key: string, label: string, value: string | undefined): void => {
    if (value !== undefined) {
      items.push({ key, label, value });
    }
  };
  const accounts = lookup.accounts ?? [];
  const schedules = lookup.schedules ?? [];
  const proxies = lookup.proxies ?? [];

  push('recordingEnabled', '启用录制', enabledSummary(config.recordingEnabled));
  push(
    'downloadEngine',
    '下载引擎',
    optionLabel(RECORDING_ENGINE_OPTIONS, config.downloadEngine ?? undefined)
  );
  push('outputFormat', '输出格式', optionLabel(OUTPUT_FORMAT_OPTIONS, config.outputFormat ?? undefined));
  push(
    'maxSegmentDurationSecs',
    '最大分片时长',
    limitSummary(config.maxSegmentDurationSecs, '秒')
  );
  push(
    'maxSegmentSizeBytes',
    '最大分片大小',
    limitSummary(config.maxSegmentSizeBytes, '字节')
  );
  push(
    'minSegmentSizeBytes',
    '最小保留分片',
    typeof config.minSegmentSizeBytes === 'number' && Number.isFinite(config.minSegmentSizeBytes)
      ? `${config.minSegmentSizeBytes} 字节`
      : undefined
  );
  push(
    'outputDirectory',
    '输出目录',
    typeof config.outputDirectory === 'string' && config.outputDirectory.trim()
      ? config.outputDirectory
      : undefined
  );
  push('recordDanmaku', '启用弹幕采集', enabledSummary(config.recordDanmaku));
  push(
    'danmakuOutput',
    '弹幕输出格式',
    optionLabel(DANMAKU_OUTPUT_OPTIONS, config.danmakuOutput ?? undefined)
  );
  push(
    'pollIntervalSecs',
    '轮询间隔',
    typeof config.pollIntervalSecs === 'number' && Number.isFinite(config.pollIntervalSecs)
      ? `${config.pollIntervalSecs} 秒`
      : undefined
  );

  if (isJsonObject(config.concurrency)) {
    const concurrency = config.concurrency;
    push(
      'concurrency.maxConcurrentDownloads',
      '最大并发下载数',
      typeof concurrency.maxConcurrentDownloads === 'number' &&
        Number.isFinite(concurrency.maxConcurrentDownloads)
        ? String(concurrency.maxConcurrentDownloads)
        : undefined
    );
    push(
      'concurrency.maxConcurrentPostprocessors',
      '最大并发后处理数',
      typeof concurrency.maxConcurrentPostprocessors === 'number' &&
        Number.isFinite(concurrency.maxConcurrentPostprocessors)
        ? String(concurrency.maxConcurrentPostprocessors)
        : undefined
    );
    if (isJsonObject(concurrency.platformLimits)) {
      for (const [platform, limit] of Object.entries(concurrency.platformLimits)) {
        if (typeof limit === 'number' && Number.isFinite(limit)) {
          push(
            `concurrency.platformLimits.${platform}`,
            `${platformLabel(platform)}并发限制`,
            String(limit)
          );
        }
      }
    }
  }

  if (typeof config.scheduleId === 'string' && config.scheduleId) {
    const schedule = schedules.find((item) => item.id === config.scheduleId);
    push('scheduleId', '录制时段', schedule?.name ?? config.scheduleId);
  }
  if (config.proxyRoute !== undefined && config.proxyRoute !== null) {
    push('proxyRoute', '代理路由', proxyRouteLabel(config.proxyRoute, proxies));
  }
  push('accountSelection', '账号策略', accountSelectionSummary(config.accountSelection, accounts));
  push('notificationsEnabled', '启用通知', enabledSummary(config.notificationsEnabled));
  push('engineOverrides', '引擎覆盖', engineOverridesSummary(config.engineOverrides));
  push('platformOptions', '平台选项', platformOptionsSummary(config.platformOptions));

  return items;
}

export interface ConfigPatchFormValues {
  recordingEnabled?: TriState;
  downloadEngine?: RecordingEngineDto;
  outputFormat?: OutputFormatDto;
  maxSegmentDurationSecs?: number | null;
  maxSegmentSizeBytes?: number | null;
  minSegmentSizeBytes?: number | null;
  outputDirectory?: string;
  recordDanmaku?: TriState;
  danmakuOutput?: DanmakuOutputFormatDto;
  pollIntervalSecs?: number | null;
  maxConcurrentDownloads?: number | null;
  maxConcurrentPostprocessors?: number | null;
  scheduleId?: string;
  proxyRouteMode?: ProxyRouteMode;
  proxyRouteSavedId?: string;
  accountSelection?: AccountSelectionFormValues;
  notificationsEnabled?: TriState;
  engineOverrides?: EngineOverridesFormValues;
  engineOverridesPreserved?: EngineOverridesPreservedValues;
  platformLimits?: PlatformLimitFormRow[];
  platformOptions?: PlatformOptionFormRow[];
  platformOptionsExtra?: Record<string, unknown>;
}

function booleanToTriState(value: boolean | null | undefined): TriState | undefined {
  if (value === undefined || value === null) {
    return undefined;
  }
  return value ? 'true' : 'false';
}

function triStateToBoolean(value: TriState | undefined): boolean | undefined {
  if (value === undefined) {
    return undefined;
  }
  return value === 'true';
}

function numberOrUndefined(value: number | null | undefined): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}

function normalizePurposes(purposes: AccountPurposeKey[] | undefined): AccountPurposeKey[] {
  if (purposes === undefined) {
    return [...ACCOUNT_PURPOSE_KEYS];
  }
  return ACCOUNT_PURPOSE_KEYS.filter((key) => purposes.includes(key));
}

function purposesToDto(purposes: AccountPurposeKey[] | undefined): AccountPurposeDto | undefined {
  const selected = normalizePurposes(purposes);
  if (selected.length === ACCOUNT_PURPOSE_KEYS.length) {
    return undefined;
  }
  return {
    check: selected.includes('check'),
    record: selected.includes('record'),
    danmaku: selected.includes('danmaku')
  };
}

function purposesFromDto(purpose: AccountPurposeDto | null | undefined): AccountPurposeKey[] {
  if (!purpose) {
    return [...ACCOUNT_PURPOSE_KEYS];
  }
  return ACCOUNT_PURPOSE_KEYS.filter((key) => purpose[key] !== false);
}

function accountSelectionToFormValue(
  value: ConfigPatchDto['accountSelection']
): AccountSelectionFormValues | undefined {
  if (!value || !isJsonObject(value)) {
    return undefined;
  }
  const mode = value.mode;
  if (mode === 'inherit' || mode === 'none') {
    return { mode };
  }
  if (mode === 'fixed') {
    return {
      mode: 'fixed',
      accountId: typeof value.accountId === 'string' ? value.accountId : '',
      purposes: purposesFromDto(value.purpose ?? undefined)
    };
  }
  if (mode === 'pool') {
    const accountIds = Array.isArray(value.accountIds)
      ? value.accountIds.filter((item): item is string => typeof item === 'string')
      : [];
    const policy: AccountPoolPolicy =
      value.policy === 'fixed' ||
      value.policy === 'prefer_ordered' ||
      value.policy === 'round_robin'
        ? value.policy
        : 'prefer_ordered';
    return {
      mode: 'pool',
      accountIds,
      policy,
      failover: typeof value.failover === 'boolean' ? value.failover : true,
      maxAttempts: typeof value.maxAttempts === 'number' ? value.maxAttempts : 3,
      anonymousFallback: value.anonymousFallback === true,
      purposes: purposesFromDto(value.purpose ?? undefined)
    };
  }
  return undefined;
}

export function accountSelectionFromForm(
  value: AccountSelectionFormValues | undefined
): JsonBuildResult<AccountSelectionPolicyDto | undefined> {
  if (!value?.mode) {
    return { ok: true, value: undefined };
  }
  if (value.mode === 'inherit' || value.mode === 'none') {
    return { ok: true, value: { mode: value.mode } };
  }
  if (value.mode === 'fixed') {
    const accountId = (value.accountId ?? '').trim();
    if (!accountId) {
      return { ok: false, error: '固定账号策略需要选择一个账号' };
    }
    const purpose = purposesToDto(value.purposes);
    return {
      ok: true,
      value: purpose
        ? { mode: 'fixed', accountId, purpose }
        : { mode: 'fixed', accountId }
    };
  }
  const accountIds = [
    ...new Set(
      (value.accountIds ?? []).map((item) => item.trim()).filter((item) => item.length > 0)
    )
  ];
  if (accountIds.length === 0) {
    return { ok: false, error: '账号池策略至少需要选择一个账号' };
  }
  if ((value.accountIds ?? []).length !== accountIds.length) {
    return { ok: false, error: '账号池策略中的账号不能重复' };
  }
  const policy: AccountPoolPolicy =
    value.policy === 'fixed' || value.policy === 'prefer_ordered' || value.policy === 'round_robin'
      ? value.policy
      : 'prefer_ordered';
  if (policy === 'fixed' && accountIds.length !== 1) {
    return { ok: false, error: '固定首个策略的账号池只能选择一个账号' };
  }
  const timeoutValue = value.maxAttempts ?? 3;
  if (!Number.isInteger(timeoutValue) || timeoutValue < 1 || timeoutValue > 10) {
    return { ok: false, error: '账号池最大尝试次数必须是 1 到 10 之间的整数' };
  }
  const purpose = purposesToDto(value.purposes);
  const selection: AccountSelectionPolicyDto = {
    mode: 'pool',
    accountIds,
    policy,
    failover: value.failover ?? true,
    maxAttempts: timeoutValue,
    anonymousFallback: value.anonymousFallback ?? false,
    ...(purpose ? { purpose } : {})
  };
  return { ok: true, value: selection };
}

const MESIO_OVERRIDE_KEYS = ['buffer_size', 'fix_flv', 'fix_hls', 'fix_dash'];
const FFMPEG_OVERRIDE_KEYS = [
  'binary_path',
  'input_args',
  'output_args',
  'timeout_secs',
  'graceful_stop_timeout_secs',
  'user_agent'
];

function pickUnknownKeys(
  source: Record<string, unknown> | undefined,
  known: string[]
): Record<string, unknown> | undefined {
  if (!source) {
    return undefined;
  }
  const extra: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(source)) {
    if (!known.includes(key)) {
      extra[key] = value;
    }
  }
  return Object.keys(extra).length > 0 ? extra : undefined;
}

function readStringArray(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) {
    return undefined;
  }
  return value.filter((item): item is string => typeof item === 'string');
}

function engineOverridesToFormValue(
  overrides: ConfigPatchDto['engineOverrides']
): {
  engineOverrides?: EngineOverridesFormValues;
  engineOverridesPreserved?: EngineOverridesPreservedValues;
} {
  if (!isJsonObject(overrides)) {
    return {};
  }
  const root = pickUnknownKeys(overrides, ['mesio', 'ffmpeg']);
  const mesioRaw = isJsonObject(overrides.mesio) ? overrides.mesio : undefined;
  const ffmpegRaw = isJsonObject(overrides.ffmpeg) ? overrides.ffmpeg : undefined;
  const mesio: EngineOverridesFormValues['mesio'] = mesioRaw
    ? {
        bufferSize:
          typeof mesioRaw.buffer_size === 'number' && Number.isFinite(mesioRaw.buffer_size)
            ? mesioRaw.buffer_size
            : undefined,
        fixFlv: typeof mesioRaw.fix_flv === 'boolean' ? booleanToTriState(mesioRaw.fix_flv) : undefined,
        fixHls: typeof mesioRaw.fix_hls === 'boolean' ? booleanToTriState(mesioRaw.fix_hls) : undefined,
        fixDash:
          typeof mesioRaw.fix_dash === 'boolean' ? booleanToTriState(mesioRaw.fix_dash) : undefined
      }
    : undefined;
  const ffmpeg: EngineOverridesFormValues['ffmpeg'] = ffmpegRaw
    ? {
        binaryPath: typeof ffmpegRaw.binary_path === 'string' ? ffmpegRaw.binary_path : undefined,
        inputArgs: readStringArray(ffmpegRaw.input_args),
        outputArgs: readStringArray(ffmpegRaw.output_args),
        timeoutSecs:
          typeof ffmpegRaw.timeout_secs === 'number' && Number.isFinite(ffmpegRaw.timeout_secs)
            ? ffmpegRaw.timeout_secs
            : undefined,
        gracefulStopTimeoutSecs:
          typeof ffmpegRaw.graceful_stop_timeout_secs === 'number' &&
          Number.isFinite(ffmpegRaw.graceful_stop_timeout_secs)
            ? ffmpegRaw.graceful_stop_timeout_secs
            : undefined,
        userAgent: typeof ffmpegRaw.user_agent === 'string' ? ffmpegRaw.user_agent : undefined
      }
    : undefined;
  const preserved: EngineOverridesPreservedValues = {
    root,
    mesio: pickUnknownKeys(mesioRaw, MESIO_OVERRIDE_KEYS),
    ffmpeg: pickUnknownKeys(ffmpegRaw, FFMPEG_OVERRIDE_KEYS)
  };
  const hasPreserved = Boolean(preserved.root || preserved.mesio || preserved.ffmpeg);
  return {
    engineOverrides: mesio || ffmpeg ? { mesio, ffmpeg } : undefined,
    engineOverridesPreserved: hasPreserved ? preserved : undefined
  };
}

function engineOverridesFromForm(
  overrides: EngineOverridesFormValues | undefined,
  preserved: EngineOverridesPreservedValues | undefined
): JsonBuildResult<Record<string, unknown> | undefined> {
  const result: Record<string, unknown> = { ...(preserved?.root ?? {}) };

  const mesio: Record<string, unknown> = { ...(preserved?.mesio ?? {}) };
  let hasMesio = Object.keys(mesio).length > 0;
  const mesioForm = overrides?.mesio;
  if (mesioForm) {
    const bufferSize = numberOrUndefined(mesioForm.bufferSize);
    if (bufferSize !== undefined) {
      if (
        !Number.isInteger(bufferSize) ||
        bufferSize < 64 * 1024 ||
        bufferSize > 64 * 1024 * 1024
      ) {
        return { ok: false, error: 'Mesio 缓冲区大小必须是 65536 到 67108864 之间的整数' };
      }
      mesio.buffer_size = bufferSize;
      hasMesio = true;
    }
    const fixFlv = triStateToBoolean(mesioForm.fixFlv);
    if (fixFlv !== undefined) {
      mesio.fix_flv = fixFlv;
      hasMesio = true;
    }
    const fixHls = triStateToBoolean(mesioForm.fixHls);
    if (fixHls !== undefined) {
      mesio.fix_hls = fixHls;
      hasMesio = true;
    }
    const fixDash = triStateToBoolean(mesioForm.fixDash);
    if (fixDash !== undefined) {
      mesio.fix_dash = fixDash;
      hasMesio = true;
    }
  }
  if (hasMesio) {
    result.mesio = mesio;
  }

  const ffmpeg: Record<string, unknown> = { ...(preserved?.ffmpeg ?? {}) };
  let hasFfmpeg = Object.keys(ffmpeg).length > 0;
  const ffmpegForm = overrides?.ffmpeg;
  if (ffmpegForm) {
    const binaryPath = ffmpegForm.binaryPath?.trim();
    if (binaryPath) {
      ffmpeg.binary_path = binaryPath;
      hasFfmpeg = true;
    }
    const timeoutSecs = numberOrUndefined(ffmpegForm.timeoutSecs);
    if (timeoutSecs !== undefined) {
      if (!Number.isInteger(timeoutSecs) || timeoutSecs < 1 || timeoutSecs > 3600) {
        return { ok: false, error: 'FFmpeg 超时时间必须是 1 到 3600 之间的整数' };
      }
      ffmpeg.timeout_secs = timeoutSecs;
      hasFfmpeg = true;
    }
    const gracefulStopTimeoutSecs = numberOrUndefined(ffmpegForm.gracefulStopTimeoutSecs);
    if (gracefulStopTimeoutSecs !== undefined) {
      if (
        !Number.isInteger(gracefulStopTimeoutSecs) ||
        gracefulStopTimeoutSecs < 1 ||
        gracefulStopTimeoutSecs > 3600
      ) {
        return { ok: false, error: 'FFmpeg 优雅停止超时必须是 1 到 3600 之间的整数' };
      }
      ffmpeg.graceful_stop_timeout_secs = gracefulStopTimeoutSecs;
      hasFfmpeg = true;
    }
    const userAgent = ffmpegForm.userAgent?.trim();
    if (userAgent) {
      ffmpeg.user_agent = userAgent;
      hasFfmpeg = true;
    }
    const inputArgs = (ffmpegForm.inputArgs ?? []).map((item) => item.trim()).filter(Boolean);
    if (inputArgs.length > 0) {
      ffmpeg.input_args = inputArgs;
      hasFfmpeg = true;
    }
    const outputArgs = (ffmpegForm.outputArgs ?? []).map((item) => item.trim()).filter(Boolean);
    if (outputArgs.length > 0) {
      ffmpeg.output_args = outputArgs;
      hasFfmpeg = true;
    }
  }
  if (hasFfmpeg) {
    result.ffmpeg = ffmpeg;
  }

  return { ok: true, value: Object.keys(result).length > 0 ? result : undefined };
}

function platformLimitsToFormValue(
  limits: Record<string, unknown> | undefined
): PlatformLimitFormRow[] | undefined {
  if (!isJsonObject(limits)) {
    return undefined;
  }
  const entries = Object.entries(limits);
  if (entries.length === 0) {
    return undefined;
  }
  return entries.map(([platform, limit]) => ({
    platform,
    limit: typeof limit === 'number' && Number.isFinite(limit) ? limit : null
  }));
}

function platformLimitsFromForm(
  rows: PlatformLimitFormRow[] | undefined
): JsonBuildResult<Record<string, number> | undefined> {
  const limits: Record<string, number> = {};
  for (const row of rows ?? []) {
    const platform = (row.platform ?? '').trim();
    const limit = row.limit;
    if (!platform && (limit === undefined || limit === null)) {
      continue;
    }
    if (!platform) {
      return { ok: false, error: '平台并发限制需要选择平台' };
    }
    if (typeof limit !== 'number' || !Number.isInteger(limit) || limit < 1 || limit > 256) {
      return { ok: false, error: `平台并发限制“${platform}”必须是 1 到 256 之间的整数` };
    }
    if (Object.prototype.hasOwnProperty.call(limits, platform)) {
      return { ok: false, error: `平台并发限制中平台“${platform}”重复` };
    }
    limits[platform] = limit;
  }
  return { ok: true, value: Object.keys(limits).length > 0 ? limits : undefined };
}

function platformOptionsToFormValues(options: ConfigPatchDto['platformOptions']): {
  platformOptions?: PlatformOptionFormRow[];
  platformOptionsExtra?: Record<string, unknown>;
} {
  if (!isJsonObject(options)) {
    return {};
  }
  const rows: PlatformOptionFormRow[] = [];
  const extra: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(options)) {
    if (
      value === null ||
      typeof value === 'string' ||
      typeof value === 'number' ||
      typeof value === 'boolean'
    ) {
      rows.push({
        key,
        valueType:
          value === null
            ? 'null'
            : typeof value === 'string'
              ? 'string'
              : typeof value === 'number'
                ? 'number'
                : 'boolean',
        value
      });
    } else {
      extra[key] = value;
    }
  }
  return {
    platformOptions: rows.length > 0 ? rows : undefined,
    platformOptionsExtra: Object.keys(extra).length > 0 ? extra : undefined
  };
}

function platformOptionsFromForm(
  rows: PlatformOptionFormRow[] | undefined,
  extra: Record<string, unknown> | undefined
): JsonBuildResult<Record<string, unknown> | undefined> {
  const result: Record<string, unknown> = { ...(extra ?? {}) };
  for (const row of rows ?? []) {
    const key = (row.key ?? '').trim();
    const valueType = row.valueType ?? 'string';
    const value = row.value;
    if (!key) {
      if (
        value === undefined ||
        value === null ||
        (typeof value === 'string' && value.length === 0)
      ) {
        continue;
      }
      return { ok: false, error: '平台选项键不能为空' };
    }
    if (Object.prototype.hasOwnProperty.call(result, key)) {
      return { ok: false, error: `平台选项键“${key}”重复` };
    }
    if (valueType === 'string') {
      result[key] = value === undefined || value === null ? '' : String(value);
    } else if (valueType === 'number') {
      const numeric =
        typeof value === 'number'
          ? value
          : typeof value === 'string' && value.trim().length > 0
            ? Number(value)
            : Number.NaN;
      if (!Number.isFinite(numeric)) {
        return { ok: false, error: `平台选项“${key}”必须是有效数字` };
      }
      result[key] = numeric;
    } else if (valueType === 'boolean') {
      if (typeof value === 'boolean') {
        result[key] = value;
      } else if (value === 'true' || value === 'false') {
        result[key] = value === 'true';
      } else {
        return { ok: false, error: `平台选项“${key}”必须是布尔值` };
      }
    } else if (valueType === 'null') {
      result[key] = null;
    } else {
      return { ok: false, error: `平台选项“${key}”类型无效` };
    }
  }
  return { ok: true, value: Object.keys(result).length > 0 ? result : undefined };
}

export function configPatchToFormValues(config: ConfigPatchDto): ConfigPatchFormValues {
  const route = proxyRouteToFormValue(config.proxyRoute);
  const engine = engineOverridesToFormValue(config.engineOverrides);
  const options = platformOptionsToFormValues(config.platformOptions);
  return {
    recordingEnabled: booleanToTriState(config.recordingEnabled),
    downloadEngine: config.downloadEngine ?? undefined,
    outputFormat: config.outputFormat ?? undefined,
    maxSegmentDurationSecs: config.maxSegmentDurationSecs ?? undefined,
    maxSegmentSizeBytes: config.maxSegmentSizeBytes ?? undefined,
    minSegmentSizeBytes: config.minSegmentSizeBytes ?? undefined,
    outputDirectory: config.outputDirectory ?? undefined,
    recordDanmaku: booleanToTriState(config.recordDanmaku),
    danmakuOutput: config.danmakuOutput ?? undefined,
    pollIntervalSecs: config.pollIntervalSecs,
    maxConcurrentDownloads: config.concurrency?.maxConcurrentDownloads,
    maxConcurrentPostprocessors: config.concurrency?.maxConcurrentPostprocessors,
    scheduleId: config.scheduleId ?? undefined,
    proxyRouteMode: route.mode,
    proxyRouteSavedId: route.savedId,
    accountSelection: accountSelectionToFormValue(config.accountSelection),
    notificationsEnabled: booleanToTriState(config.notificationsEnabled),
    engineOverrides: engine.engineOverrides,
    engineOverridesPreserved: engine.engineOverridesPreserved,
    platformLimits: platformLimitsToFormValue(
      config.concurrency?.platformLimits as Record<string, unknown> | undefined
    ),
    platformOptions: options.platformOptions,
    platformOptionsExtra: options.platformOptionsExtra
  };
}

export function configPatchFormToRequest(
  values: ConfigPatchFormValues
): JsonBuildResult<ConfigPatchDto> {
  const config: ConfigPatchDto = {};

  const recordingEnabled = triStateToBoolean(values.recordingEnabled);
  if (recordingEnabled !== undefined) config.recordingEnabled = recordingEnabled;
  if (values.downloadEngine) config.downloadEngine = values.downloadEngine;
  if (values.outputFormat) config.outputFormat = values.outputFormat;

  const maxSegmentDurationSecs = numberOrUndefined(values.maxSegmentDurationSecs);
  if (maxSegmentDurationSecs !== undefined) config.maxSegmentDurationSecs = maxSegmentDurationSecs;

  const maxSegmentSizeBytes = numberOrUndefined(values.maxSegmentSizeBytes);
  if (maxSegmentSizeBytes !== undefined) config.maxSegmentSizeBytes = maxSegmentSizeBytes;

  const minSegmentSizeBytes = numberOrUndefined(values.minSegmentSizeBytes);
  if (minSegmentSizeBytes !== undefined) config.minSegmentSizeBytes = minSegmentSizeBytes;

  const outputDirectory = values.outputDirectory?.trim();
  if (outputDirectory) config.outputDirectory = outputDirectory;

  const recordDanmaku = triStateToBoolean(values.recordDanmaku);
  if (recordDanmaku !== undefined) config.recordDanmaku = recordDanmaku;
  if (values.danmakuOutput) config.danmakuOutput = values.danmakuOutput;

  const pollIntervalSecs = numberOrUndefined(values.pollIntervalSecs);
  if (pollIntervalSecs !== undefined) config.pollIntervalSecs = pollIntervalSecs;

  const concurrency: NonNullable<ConfigPatchDto['concurrency']> = {};
  let hasConcurrency = false;
  const maxConcurrentDownloads = numberOrUndefined(values.maxConcurrentDownloads);
  if (maxConcurrentDownloads !== undefined) {
    concurrency.maxConcurrentDownloads = maxConcurrentDownloads;
    hasConcurrency = true;
  }
  const maxConcurrentPostprocessors = numberOrUndefined(values.maxConcurrentPostprocessors);
  if (maxConcurrentPostprocessors !== undefined) {
    concurrency.maxConcurrentPostprocessors = maxConcurrentPostprocessors;
    hasConcurrency = true;
  }
  const platformLimits = platformLimitsFromForm(values.platformLimits);
  if (!platformLimits.ok) return platformLimits;
  if (platformLimits.value) {
    concurrency.platformLimits = platformLimits.value;
    hasConcurrency = true;
  }
  if (hasConcurrency) config.concurrency = concurrency;

  const scheduleId = values.scheduleId?.trim();
  if (scheduleId) config.scheduleId = scheduleId;

  if (values.proxyRouteMode) {
    const route = proxyRouteFromForm(values.proxyRouteMode, values.proxyRouteSavedId);
    if (!route.ok) return route;
    config.proxyRoute = route.value;
  }

  const accountSelection = accountSelectionFromForm(values.accountSelection);
  if (!accountSelection.ok) return accountSelection;
  if (accountSelection.value) config.accountSelection = accountSelection.value;

  const notificationsEnabled = triStateToBoolean(values.notificationsEnabled);
  if (notificationsEnabled !== undefined) config.notificationsEnabled = notificationsEnabled;

  const engineOverrides = engineOverridesFromForm(
    values.engineOverrides,
    values.engineOverridesPreserved
  );
  if (!engineOverrides.ok) return engineOverrides;
  if (engineOverrides.value) config.engineOverrides = engineOverrides.value;

  const platformOptions = platformOptionsFromForm(
    values.platformOptions,
    values.platformOptionsExtra
  );
  if (!platformOptions.ok) return platformOptions;
  if (platformOptions.value) config.platformOptions = platformOptions.value;

  return { ok: true, value: config };
}

export interface TemplateFormValues extends ConfigPatchFormValues {
  name: string;
  platform?: string;
}

export function templateFormValues(template?: ConfigTemplateResponse): TemplateFormValues {
  if (!template) {
    return { name: '' };
  }
  return {
    name: template.name,
    platform: template.platform ?? undefined,
    ...configPatchToFormValues(template.config)
  };
}

export function templateFormToRequest(
  values: TemplateFormValues
): JsonBuildResult<{ config: ConfigPatchDto; name: string; platform?: string | null }> {
  const name = values.name.trim();
  if (!name) {
    return { ok: false, error: '请输入模板名称' };
  }
  const built = configPatchFormToRequest(values);
  if (!built.ok) {
    return built;
  }
  return {
    ok: true,
    value: {
      name,
      platform: values.platform?.trim() || null,
      config: built.value
    }
  };
}

export interface WeeklyWindowFormValues {
  daysOfWeek?: WeekdayDto[];
  startTime?: string;
  endTime?: string;
  timezone?: string;
}

export interface ScheduleFormValues {
  name: string;
  enabled: boolean;
  weeklyWindows?: WeeklyWindowFormValues[];
  cronExpression?: string;
  cronTimezone?: string;
  categories?: string[];
}

export function scheduleToFormValues(schedule?: RecordingScheduleResponse): ScheduleFormValues {
  if (!schedule) {
    return { name: '', enabled: true, weeklyWindows: [], categories: [] };
  }
  return {
    name: schedule.name,
    enabled: schedule.enabled,
    weeklyWindows: schedule.weeklyWindows.map((window) => ({
      daysOfWeek: window.daysOfWeek,
      startTime: window.startTime,
      endTime: window.endTime,
      timezone: window.timezone ?? undefined
    })),
    cronExpression: schedule.cronExpression ?? undefined,
    cronTimezone: schedule.cronTimezone ?? undefined,
    categories: schedule.categories
  };
}

export function scheduleFormToRequest(values: ScheduleFormValues): RecordingScheduleRequest {
  return {
    name: values.name.trim(),
    enabled: values.enabled,
    weeklyWindows: (values.weeklyWindows ?? []).map((window) => ({
      daysOfWeek: window.daysOfWeek ?? [],
      startTime: (window.startTime ?? '').trim(),
      endTime: (window.endTime ?? '').trim(),
      timezone: window.timezone?.trim() || null
    })),
    cronExpression: values.cronExpression?.trim() || null,
    cronTimezone: values.cronTimezone?.trim() || null,
    categories: values.categories ?? []
  };
}

export function formatWeeklyWindows(windows: WeeklyWindowDto[]): string {
  if (windows.length === 0) {
    return '不限时段';
  }
  return windows
    .map((window) => {
      const weekdays = window.daysOfWeek
        .map((day) => WEEKDAY_OPTIONS.find((option) => option.value === day)?.label ?? day)
        .join('、');
      const timezone = window.timezone ? `（${window.timezone}）` : '';
      return `${weekdays || '未选星期'} ${window.startTime}–${window.endTime}${timezone}`;
    })
    .join('；');
}

export interface ProxyFormValues {
  name: string;
  scheme: ProxySchemeDto;
  host: string;
  port: number;
  username?: string;
  password?: string;
}

export function proxyToFormValues(proxy?: SavedProxyResponse): ProxyFormValues {
  if (!proxy) {
    return { name: '', scheme: 'http', host: '', port: 1080 };
  }
  return {
    name: proxy.name,
    scheme: proxy.scheme,
    host: proxy.host,
    port: proxy.port,
    username: proxy.username ?? undefined,
    password: ''
  };
}

export function proxyFormToRequest(values: ProxyFormValues): SavedProxyRequest {
  const password = values.password?.trim();
  return {
    name: values.name.trim(),
    scheme: values.scheme,
    host: values.host.trim(),
    port: values.port,
    username: values.username?.trim() || null,
    password: password ? password : undefined
  };
}

export interface AccountFormValues {
  platform: string;
  name: string;
  enabled: boolean;
  priority: number;
  proxyRouteMode: ProxyRouteMode;
  proxyRouteSavedId?: string;
  usePurposeCheck: boolean;
  usePurposeRecord: boolean;
  usePurposeDanmaku: boolean;
  cookie?: string;
  token?: string;
  refreshToken?: string;
}

export function accountToFormValues(account?: PlatformAccountResponse): AccountFormValues {
  if (!account) {
    return {
      platform: 'douyin',
      name: '',
      enabled: true,
      priority: 0,
      proxyRouteMode: 'inherit',
      usePurposeCheck: true,
      usePurposeRecord: true,
      usePurposeDanmaku: true,
      cookie: '',
      token: '',
      refreshToken: ''
    };
  }
  const route = proxyRouteToFormValue(account.proxyRoute);
  return {
    platform: account.platform,
    name: account.name,
    enabled: account.enabled,
    priority: account.priority,
    proxyRouteMode: route.mode ?? 'inherit',
    proxyRouteSavedId: route.savedId,
    usePurposeCheck: account.usePurpose.check ?? true,
    usePurposeRecord: account.usePurpose.record ?? true,
    usePurposeDanmaku: account.usePurpose.danmaku ?? true,
    cookie: '',
    token: '',
    refreshToken: ''
  };
}

export function accountFormToRequest(
  values: AccountFormValues
): JsonBuildResult<PlatformAccountRequest> {
  const name = values.name.trim();
  if (!name) {
    return { ok: false, error: '请输入账号名称' };
  }
  const platform = values.platform.trim();
  if (!platform) {
    return { ok: false, error: '请选择平台' };
  }
  const route = proxyRouteFromForm(values.proxyRouteMode, values.proxyRouteSavedId);
  if (!route.ok) {
    return route;
  }
  const cookie = values.cookie?.trim();
  const token = values.token?.trim();
  const refreshToken = values.refreshToken?.trim();
  const request: PlatformAccountRequest = {
    platform,
    name,
    enabled: values.enabled,
    priority: values.priority,
    proxyRoute: route.value,
    usePurpose: {
      check: values.usePurposeCheck,
      record: values.usePurposeRecord,
      danmaku: values.usePurposeDanmaku
    }
  };
  if (cookie) request.cookie = cookie;
  if (token) request.token = token;
  if (refreshToken) request.refreshToken = refreshToken;
  return { ok: true, value: request };
}

export function accountPurposeSummary(purpose: AccountPurposeDto): string {
  const labels: string[] = [];
  if (purpose.check) labels.push('检查');
  if (purpose.record) labels.push('录制');
  if (purpose.danmaku) labels.push('弹幕');
  return labels.length > 0 ? labels.join(' / ') : '未启用';
}

export function accountSecretSummary(account: PlatformAccountResponse): string {
  const labels: string[] = [];
  if (account.hasCookie) labels.push('Cookie');
  if (account.hasToken) labels.push('Token');
  if (account.hasRefreshToken) labels.push('刷新令牌');
  return labels.length > 0 ? labels.join(' / ') : '无';
}
