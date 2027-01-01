import type { EngineConfigRequest, EngineConfigResponse } from '@insight/api-client';

import { isJsonObject } from '@/utils/json';
import type { JsonBuildResult } from '@/utils/json';

export const SCOPE_KIND_OPTIONS = [
  { label: '全局（global）', value: 'global' },
  { label: '直链下载（direct_download）', value: 'direct_download' },
  { label: '平台（platform）', value: 'platform' },
  { label: '房间（room）', value: 'room' },
  { label: '模板（template）', value: 'template' }
];

export const ENGINE_KIND_OPTIONS = [
  { label: 'Mesio（内置 Rust 下载器）', value: 'mesio' },
  { label: 'FFmpeg（内置 FFmpeg）', value: 'ffmpeg' }
];

export const PROTOCOL_OPTIONS = [
  { label: '自动探测（auto）', value: 'auto' },
  { label: 'HLS（hls）', value: 'hls' },
  { label: 'HTTP-FLV（flv）', value: 'flv' },
  { label: 'MPEG-DASH（dash）', value: 'dash' }
];

export const HTTP_VERSION_OPTIONS = [
  { label: '自动协商（auto）', value: 'auto' },
  { label: '仅 HTTP/1.1（http1_only）', value: 'http1_only' },
  { label: '仅 HTTP/2（http2_only）', value: 'http2_only' }
];

export const DRM_KIND_OPTIONS = [
  { label: '禁用（拒绝加密流）', value: 'disabled' },
  { label: '静态密钥', value: 'static' },
  { label: 'HTTP 密钥服务', value: 'http' }
];

export const FIX_STRATEGY_OPTIONS = [
  { label: '宽松（relaxed）', value: 'relaxed' },
  { label: '严格（strict）', value: 'strict' }
];

export const SEQUENCE_HEADER_CHANGE_MODE_OPTIONS = [
  { label: 'CRC32 校验', value: 'crc32' },
  { label: '语义签名', value: 'semantic_signature' }
];

export const CONTINUITY_MODE_OPTIONS = [
  { label: '跨分片连续', value: 'continuous' },
  { label: '分片后重置', value: 'reset' }
];

export interface KeyValueRowFormValue {
  key?: string;
  value?: string;
}

export interface EngineConfigFormValues {
  kind: 'mesio' | 'ffmpeg';
  protocol: 'auto' | 'hls' | 'flv' | 'dash';
  raw_mode: boolean;
  mesio: {
    channel_size: number | null;
    flv_buffer_size_bytes: number | null;
    flv_media_stall_timeout_secs: number | null;
    hls_concurrency: number | null;
    hls_playlist_fetch_timeout_secs: number | null;
    hls_playlist_refresh_interval_secs: number | null;
    hls_playlist_retries: number | null;
    hls_segment_timeout_secs: number | null;
    hls_segment_retries: number | null;
    hls_segment_retry_deadline_secs: number | null;
    hls_max_stall_secs: number | null;
    dash_concurrency: number | null;
    dash_manifest_timeout_secs: number | null;
    dash_min_refresh_interval_secs: number | null;
    dash_manifest_retries: number | null;
    dash_segment_timeout_secs: number | null;
    dash_segment_retries: number | null;
    dash_include_video: boolean;
    dash_include_audio: boolean;
    dash_audio_language: string;
    retry_delay_base_ms: number | null;
    max_retry_delay_ms: number | null;
  };
  ffmpeg: {
    input_options: KeyValueRowFormValue[];
    extra_input_args: string[];
    probe_size_bytes: number | null;
    analyze_duration_us: number | null;
    reconnect: boolean;
    reconnect_delay_secs: number | null;
    max_reconnect_retries: number | null;
    rw_timeout_secs: number | null;
    max_muxing_queue_size: number | null;
  };
  fix: {
    enabled: boolean;
    flv: {
      duplicate_tag_filtering: boolean;
      duplicate_window_tags: number | null;
      duplicate_window_bytes: number | null;
      replay_backjump_threshold_ms: number | null;
      replay_offset_matching: boolean;
      drop_duplicate_sequence_headers: boolean;
      repair_strategy: string;
      sequence_header_change_mode: string;
      continuity_mode: string;
      keyframe_index: boolean;
    };
    hls: {
      defragment: boolean;
      split_segments: boolean;
      segment_limiter: boolean;
    };
    mp4: {
      validate_fragments: boolean;
      recover_truncated: boolean;
    };
  };
  drm: {
    kind: 'disabled' | 'static' | 'http';
    static: {
      key_specs: string[];
      key_file: string;
    };
    http: {
      url: string;
      headers: KeyValueRowFormValue[];
      timeout_secs: number | null;
    };
  };
  cdn: {
    preferred_hosts: string[];
    blacklisted_hosts: string[];
    compare_sources: boolean;
    comparison_timeout_secs: number | null;
    comparison_sample_bytes: number | null;
    failover_enabled: boolean;
    candidate_urls: string[];
    max_sources: number | null;
  };
  url_refresh: {
    enabled: boolean;
    lead_secs: number | null;
    retry_interval_secs: number | null;
    max_attempts: number | null;
  };
  split: {
    enabled: boolean;
    max_file_size_bytes: number | null;
    max_duration_secs: number | null;
    lossless: boolean;
    split_on_title_change: boolean;
    manual_split_enabled: boolean;
  };
  output: {
    template: string;
    sanitize: boolean;
    max_segment_chars: number | null;
  };
  http: {
    headers: KeyValueRowFormValue[];
    cookies: string;
    proxy: string;
    use_system_proxy: boolean;
    user_agent: string;
    timeout_secs: number | null;
    connect_timeout_secs: number | null;
    read_timeout_secs: number | null;
    follow_redirects: boolean;
    http_version: 'auto' | 'http1_only' | 'http2_only';
    params: KeyValueRowFormValue[];
    force_ipv4: boolean;
    force_ipv6: boolean;
  };
}

export function createDefaultEngineConfigFormValues(): EngineConfigFormValues {
  return {
    kind: 'mesio',
    protocol: 'auto',
    raw_mode: false,
    mesio: {
      channel_size: 64,
      flv_buffer_size_bytes: 64 * 1024,
      flv_media_stall_timeout_secs: 90,
      hls_concurrency: 3,
      hls_playlist_fetch_timeout_secs: 15,
      hls_playlist_refresh_interval_secs: 1,
      hls_playlist_retries: 5,
      hls_segment_timeout_secs: 10,
      hls_segment_retries: 3,
      hls_segment_retry_deadline_secs: 45,
      hls_max_stall_secs: 60,
      dash_concurrency: 5,
      dash_manifest_timeout_secs: 15,
      dash_min_refresh_interval_secs: 1,
      dash_manifest_retries: 5,
      dash_segment_timeout_secs: 10,
      dash_segment_retries: 3,
      dash_include_video: true,
      dash_include_audio: true,
      dash_audio_language: '',
      retry_delay_base_ms: 500,
      max_retry_delay_ms: 10_000
    },
    ffmpeg: {
      input_options: [],
      extra_input_args: [],
      probe_size_bytes: 5 * 1024 * 1024,
      analyze_duration_us: 5_000_000,
      reconnect: true,
      reconnect_delay_secs: 2,
      max_reconnect_retries: 5,
      rw_timeout_secs: 30,
      max_muxing_queue_size: 4096
    },
    fix: {
      enabled: true,
      flv: {
        duplicate_tag_filtering: true,
        duplicate_window_tags: 8 * 1024,
        duplicate_window_bytes: 16 * 1024 * 1024,
        replay_backjump_threshold_ms: 2_000,
        replay_offset_matching: false,
        drop_duplicate_sequence_headers: false,
        repair_strategy: 'relaxed',
        sequence_header_change_mode: 'crc32',
        continuity_mode: 'reset',
        keyframe_index: true
      },
      hls: {
        defragment: true,
        split_segments: true,
        segment_limiter: true
      },
      mp4: {
        validate_fragments: true,
        recover_truncated: false
      }
    },
    drm: {
      kind: 'disabled',
      static: {
        key_specs: [],
        key_file: ''
      },
      http: {
        url: '',
        headers: [],
        timeout_secs: 10
      }
    },
    cdn: {
      preferred_hosts: [],
      blacklisted_hosts: [],
      compare_sources: false,
      comparison_timeout_secs: 5,
      comparison_sample_bytes: 256 * 1024,
      failover_enabled: true,
      candidate_urls: [],
      max_sources: 16
    },
    url_refresh: {
      enabled: false,
      lead_secs: 600,
      retry_interval_secs: 60,
      max_attempts: 3
    },
    split: {
      enabled: true,
      max_file_size_bytes: 0,
      max_duration_secs: null,
      lossless: true,
      split_on_title_change: true,
      manual_split_enabled: true
    },
    output: {
      template:
        '{platform}/{streamer}/{title}_{year}{month}{day}_{hour}{minute}{second}',
      sanitize: true,
      max_segment_chars: 120
    },
    http: {
      headers: [],
      cookies: '',
      proxy: '',
      use_system_proxy: true,
      user_agent: '',
      timeout_secs: 0,
      connect_timeout_secs: 30,
      read_timeout_secs: 30,
      follow_redirects: true,
      http_version: 'auto',
      params: [],
      force_ipv4: false,
      force_ipv6: false
    }
  };
}

export function scopeRequiresReference(scopeKind: string): boolean {
  return scopeKind === 'platform' || scopeKind === 'room' || scopeKind === 'template';
}

export function formatEngineScope(scopeKind: string, scopeRef: string | null | undefined): string {
  const base = SCOPE_KIND_OPTIONS.find((option) => option.value === scopeKind)?.label ?? scopeKind;
  const reference = scopeRef?.trim();
  if (!reference) {
    return base.replace(/（.*）$/, '');
  }
  const short = base.replace(/（.*）$/, '');
  return `${short}：${reference}`;
}

export function engineConfigSummary(config: object | null | undefined): string {
  if (!isJsonObject(config)) {
    return '—';
  }
  const kind = typeof config.kind === 'string' ? config.kind : undefined;
  const protocol = typeof config.protocol === 'string' ? config.protocol : undefined;
  const rawMode = config.raw_mode === true;
  const parts = [kind, protocol, rawMode ? 'raw' : undefined].filter(
    (item): item is string => Boolean(item)
  );
  return parts.length > 0 ? parts.join(' · ') : '—';
}

const ENGINE_KIND_SUMMARY_LABELS: Record<string, string> = {
  mesio: 'Mesio',
  ffmpeg: 'FFmpeg'
};

const ENGINE_PROTOCOL_SUMMARY_LABELS: Record<string, string> = {
  auto: '自动探测',
  hls: 'HLS',
  flv: 'HTTP-FLV',
  dash: 'MPEG-DASH'
};

const DRM_KIND_SUMMARY_LABELS: Record<string, string> = {
  disabled: '禁用',
  static: '静态密钥',
  http: 'HTTP 密钥服务'
};

/** Build human-readable chips for a stored engine configuration. */
export function engineConfigSummaryItems(config: object | null | undefined): string[] {
  if (!isJsonObject(config)) {
    return [];
  }
  const items: string[] = [];
  if (typeof config.kind === 'string') {
    items.push(`引擎：${ENGINE_KIND_SUMMARY_LABELS[config.kind] ?? config.kind}`);
  }
  if (typeof config.protocol === 'string') {
    items.push(`协议：${ENGINE_PROTOCOL_SUMMARY_LABELS[config.protocol] ?? config.protocol}`);
  }
  if (config.raw_mode === true) {
    items.push('原始模式');
  }
  const fix = isJsonObject(config.fix) ? config.fix : undefined;
  if (fix && typeof fix.enabled === 'boolean') {
    items.push(`修复管线：${fix.enabled ? '开启' : '关闭'}`);
  }
  const drm = isJsonObject(config.drm) ? config.drm : undefined;
  if (drm && typeof drm.kind === 'string') {
    items.push(`DRM：${DRM_KIND_SUMMARY_LABELS[drm.kind] ?? drm.kind}`);
  }
  const split = isJsonObject(config.split) ? config.split : undefined;
  if (split && typeof split.enabled === 'boolean') {
    items.push(`分片：${split.enabled ? '开启' : '关闭'}`);
  }
  return items;
}

export interface EngineFormValues {
  name: string;
  scopeKind: string;
  scopeRef?: string;
  config: EngineConfigFormValues;
}

function readNumber(
  raw: Record<string, unknown>,
  key: string,
  fallback: number | null
): number | null {
  const value = raw[key];
  if (value === null) {
    return null;
  }
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

function requireNumber(
  raw: Record<string, unknown>,
  key: string,
  fallback: number,
  nullable = false
): number | null {
  const value = raw[key];
  if (value === null && nullable) {
    return null;
  }
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

function readBoolean(raw: Record<string, unknown>, key: string, fallback: boolean): boolean {
  return typeof raw[key] === 'boolean' ? (raw[key] as boolean) : fallback;
}

function readString(raw: Record<string, unknown>, key: string, fallback: string): string {
  return typeof raw[key] === 'string' ? (raw[key] as string) : fallback;
}

function readStringArray(raw: Record<string, unknown>, key: string, fallback: string[] = []): string[] {
  const value = raw[key];
  if (!Array.isArray(value)) {
    return [...fallback];
  }
  return value.filter((item): item is string => typeof item === 'string');
}

function mapToRows(value: unknown): KeyValueRowFormValue[] {
  if (!isJsonObject(value)) {
    return [];
  }
  return Object.entries(value).map(([key, item]) => ({
    key,
    value: typeof item === 'string' ? item : item === null || item === undefined ? '' : String(item)
  }));
}

function paramsToRows(value: unknown): KeyValueRowFormValue[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const rows: KeyValueRowFormValue[] = [];
  for (const item of value) {
    if (Array.isArray(item) && item.length >= 2) {
      rows.push({ key: String(item[0] ?? ''), value: String(item[1] ?? '') });
    }
  }
  return rows;
}

function readEngineConfig(config: unknown): EngineConfigFormValues {
  const defaults = createDefaultEngineConfigFormValues();
  if (!isJsonObject(config)) {
    return defaults;
  }
  const raw = config;
  const mesioRaw = isJsonObject(raw.mesio) ? raw.mesio : {};
  const ffmpegRaw = isJsonObject(raw.ffmpeg) ? raw.ffmpeg : {};
  const fixRaw = isJsonObject(raw.fix) ? raw.fix : {};
  const flvRaw = isJsonObject(fixRaw.flv) ? fixRaw.flv : {};
  const hlsRaw = isJsonObject(fixRaw.hls) ? fixRaw.hls : {};
  const mp4Raw = isJsonObject(fixRaw.mp4) ? fixRaw.mp4 : {};
  const drmRaw = isJsonObject(raw.drm) ? raw.drm : {};
  const drmKind =
    drmRaw.kind === 'static' || drmRaw.kind === 'http' || drmRaw.kind === 'disabled'
      ? drmRaw.kind
      : defaults.drm.kind;
  const cdnRaw = isJsonObject(raw.cdn) ? raw.cdn : {};
  const urlRefreshRaw = isJsonObject(raw.url_refresh) ? raw.url_refresh : {};
  const splitRaw = isJsonObject(raw.split) ? raw.split : {};
  const outputRaw = isJsonObject(raw.output) ? raw.output : {};
  const httpRaw = isJsonObject(raw.http) ? raw.http : {};

  return {
    kind: raw.kind === 'ffmpeg' || raw.kind === 'mesio' ? raw.kind : defaults.kind,
    protocol:
      raw.protocol === 'hls' ||
      raw.protocol === 'flv' ||
      raw.protocol === 'dash' ||
      raw.protocol === 'auto'
        ? raw.protocol
        : defaults.protocol,
    raw_mode: readBoolean(raw, 'raw_mode', defaults.raw_mode),
    mesio: {
      channel_size: requireNumber(mesioRaw, 'channel_size', defaults.mesio.channel_size!),
      flv_buffer_size_bytes: requireNumber(
        mesioRaw,
        'flv_buffer_size_bytes',
        defaults.mesio.flv_buffer_size_bytes!
      ),
      flv_media_stall_timeout_secs: readNumber(
        mesioRaw,
        'flv_media_stall_timeout_secs',
        defaults.mesio.flv_media_stall_timeout_secs
      ),
      hls_concurrency: requireNumber(
        mesioRaw,
        'hls_concurrency',
        defaults.mesio.hls_concurrency!
      ),
      hls_playlist_fetch_timeout_secs: requireNumber(
        mesioRaw,
        'hls_playlist_fetch_timeout_secs',
        defaults.mesio.hls_playlist_fetch_timeout_secs!
      ),
      hls_playlist_refresh_interval_secs: requireNumber(
        mesioRaw,
        'hls_playlist_refresh_interval_secs',
        defaults.mesio.hls_playlist_refresh_interval_secs!
      ),
      hls_playlist_retries: requireNumber(
        mesioRaw,
        'hls_playlist_retries',
        defaults.mesio.hls_playlist_retries!
      ),
      hls_segment_timeout_secs: requireNumber(
        mesioRaw,
        'hls_segment_timeout_secs',
        defaults.mesio.hls_segment_timeout_secs!
      ),
      hls_segment_retries: requireNumber(
        mesioRaw,
        'hls_segment_retries',
        defaults.mesio.hls_segment_retries!
      ),
      hls_segment_retry_deadline_secs: readNumber(
        mesioRaw,
        'hls_segment_retry_deadline_secs',
        defaults.mesio.hls_segment_retry_deadline_secs
      ),
      hls_max_stall_secs: readNumber(
        mesioRaw,
        'hls_max_stall_secs',
        defaults.mesio.hls_max_stall_secs
      ),
      dash_concurrency: requireNumber(
        mesioRaw,
        'dash_concurrency',
        defaults.mesio.dash_concurrency!
      ),
      dash_manifest_timeout_secs: requireNumber(
        mesioRaw,
        'dash_manifest_timeout_secs',
        defaults.mesio.dash_manifest_timeout_secs!
      ),
      dash_min_refresh_interval_secs: requireNumber(
        mesioRaw,
        'dash_min_refresh_interval_secs',
        defaults.mesio.dash_min_refresh_interval_secs!
      ),
      dash_manifest_retries: requireNumber(
        mesioRaw,
        'dash_manifest_retries',
        defaults.mesio.dash_manifest_retries!
      ),
      dash_segment_timeout_secs: requireNumber(
        mesioRaw,
        'dash_segment_timeout_secs',
        defaults.mesio.dash_segment_timeout_secs!
      ),
      dash_segment_retries: requireNumber(
        mesioRaw,
        'dash_segment_retries',
        defaults.mesio.dash_segment_retries!
      ),
      dash_include_video: readBoolean(
        mesioRaw,
        'dash_include_video',
        defaults.mesio.dash_include_video
      ),
      dash_include_audio: readBoolean(
        mesioRaw,
        'dash_include_audio',
        defaults.mesio.dash_include_audio
      ),
      dash_audio_language: readString(mesioRaw, 'dash_audio_language', '') ?? '',
      retry_delay_base_ms: requireNumber(
        mesioRaw,
        'retry_delay_base_ms',
        defaults.mesio.retry_delay_base_ms!
      ),
      max_retry_delay_ms: requireNumber(
        mesioRaw,
        'max_retry_delay_ms',
        defaults.mesio.max_retry_delay_ms!
      )
    },
    ffmpeg: {
      input_options: mapToRows(ffmpegRaw.input_options),
      extra_input_args: readStringArray(ffmpegRaw, 'extra_input_args'),
      probe_size_bytes: requireNumber(
        ffmpegRaw,
        'probe_size_bytes',
        defaults.ffmpeg.probe_size_bytes!
      ),
      analyze_duration_us: requireNumber(
        ffmpegRaw,
        'analyze_duration_us',
        defaults.ffmpeg.analyze_duration_us!
      ),
      reconnect: readBoolean(ffmpegRaw, 'reconnect', defaults.ffmpeg.reconnect),
      reconnect_delay_secs: requireNumber(
        ffmpegRaw,
        'reconnect_delay_secs',
        defaults.ffmpeg.reconnect_delay_secs!
      ),
      max_reconnect_retries: requireNumber(
        ffmpegRaw,
        'max_reconnect_retries',
        defaults.ffmpeg.max_reconnect_retries!
      ),
      rw_timeout_secs: requireNumber(
        ffmpegRaw,
        'rw_timeout_secs',
        defaults.ffmpeg.rw_timeout_secs!
      ),
      max_muxing_queue_size: requireNumber(
        ffmpegRaw,
        'max_muxing_queue_size',
        defaults.ffmpeg.max_muxing_queue_size!
      )
    },
    fix: {
      enabled: readBoolean(fixRaw, 'enabled', defaults.fix.enabled),
      flv: {
        duplicate_tag_filtering: readBoolean(
          flvRaw,
          'duplicate_tag_filtering',
          defaults.fix.flv.duplicate_tag_filtering
        ),
        duplicate_window_tags: requireNumber(
          flvRaw,
          'duplicate_window_tags',
          defaults.fix.flv.duplicate_window_tags!
        ),
        duplicate_window_bytes: requireNumber(
          flvRaw,
          'duplicate_window_bytes',
          defaults.fix.flv.duplicate_window_bytes!
        ),
        replay_backjump_threshold_ms: requireNumber(
          flvRaw,
          'replay_backjump_threshold_ms',
          defaults.fix.flv.replay_backjump_threshold_ms!
        ),
        replay_offset_matching: readBoolean(
          flvRaw,
          'replay_offset_matching',
          defaults.fix.flv.replay_offset_matching
        ),
        drop_duplicate_sequence_headers: readBoolean(
          flvRaw,
          'drop_duplicate_sequence_headers',
          defaults.fix.flv.drop_duplicate_sequence_headers
        ),
        repair_strategy: readString(
          flvRaw,
          'repair_strategy',
          defaults.fix.flv.repair_strategy
        ),
        sequence_header_change_mode: readString(
          flvRaw,
          'sequence_header_change_mode',
          defaults.fix.flv.sequence_header_change_mode
        ),
        continuity_mode: readString(flvRaw, 'continuity_mode', defaults.fix.flv.continuity_mode),
        keyframe_index: readBoolean(flvRaw, 'keyframe_index', defaults.fix.flv.keyframe_index)
      },
      hls: {
        defragment: readBoolean(hlsRaw, 'defragment', defaults.fix.hls.defragment),
        split_segments: readBoolean(hlsRaw, 'split_segments', defaults.fix.hls.split_segments),
        segment_limiter: readBoolean(hlsRaw, 'segment_limiter', defaults.fix.hls.segment_limiter)
      },
      mp4: {
        validate_fragments: readBoolean(
          mp4Raw,
          'validate_fragments',
          defaults.fix.mp4.validate_fragments
        ),
        recover_truncated: readBoolean(
          mp4Raw,
          'recover_truncated',
          defaults.fix.mp4.recover_truncated
        )
      }
    },
    drm: {
      kind: drmKind,
      static: {
        key_specs: readStringArray(drmRaw, 'key_specs'),
        key_file: readString(drmRaw, 'key_file', '') ?? ''
      },
      http: {
        url: readString(drmRaw, 'url', '') ?? '',
        headers: mapToRows(drmRaw.headers),
        timeout_secs: requireNumber(
          drmRaw,
          'timeout_secs',
          defaults.drm.http.timeout_secs ?? 10
        )
      }
    },
    cdn: {
      preferred_hosts: readStringArray(cdnRaw, 'preferred_hosts'),
      blacklisted_hosts: readStringArray(cdnRaw, 'blacklisted_hosts'),
      compare_sources: readBoolean(cdnRaw, 'compare_sources', defaults.cdn.compare_sources),
      comparison_timeout_secs: requireNumber(
        cdnRaw,
        'comparison_timeout_secs',
        defaults.cdn.comparison_timeout_secs!
      ),
      comparison_sample_bytes: requireNumber(
        cdnRaw,
        'comparison_sample_bytes',
        defaults.cdn.comparison_sample_bytes!
      ),
      failover_enabled: readBoolean(
        cdnRaw,
        'failover_enabled',
        defaults.cdn.failover_enabled
      ),
      candidate_urls: readStringArray(cdnRaw, 'candidate_urls'),
      max_sources: requireNumber(cdnRaw, 'max_sources', defaults.cdn.max_sources!)
    },
    url_refresh: {
      enabled: readBoolean(urlRefreshRaw, 'enabled', defaults.url_refresh.enabled),
      lead_secs: requireNumber(
        urlRefreshRaw,
        'lead_secs',
        defaults.url_refresh.lead_secs!
      ),
      retry_interval_secs: requireNumber(
        urlRefreshRaw,
        'retry_interval_secs',
        defaults.url_refresh.retry_interval_secs!
      ),
      max_attempts: requireNumber(
        urlRefreshRaw,
        'max_attempts',
        defaults.url_refresh.max_attempts!
      )
    },
    split: {
      enabled: readBoolean(splitRaw, 'enabled', defaults.split.enabled),
      max_file_size_bytes: requireNumber(
        splitRaw,
        'max_file_size_bytes',
        defaults.split.max_file_size_bytes!
      ),
      max_duration_secs: readNumber(
        splitRaw,
        'max_duration_secs',
        defaults.split.max_duration_secs
      ),
      lossless: readBoolean(splitRaw, 'lossless', defaults.split.lossless),
      split_on_title_change: readBoolean(
        splitRaw,
        'split_on_title_change',
        defaults.split.split_on_title_change
      ),
      manual_split_enabled: readBoolean(
        splitRaw,
        'manual_split_enabled',
        defaults.split.manual_split_enabled
      )
    },
    output: {
      template: readString(outputRaw, 'template', defaults.output.template),
      sanitize: readBoolean(outputRaw, 'sanitize', defaults.output.sanitize),
      max_segment_chars: requireNumber(
        outputRaw,
        'max_segment_chars',
        defaults.output.max_segment_chars!
      )
    },
    http: {
      headers: mapToRows(httpRaw.headers),
      cookies: readString(httpRaw, 'cookies', '') ?? '',
      proxy: readString(httpRaw, 'proxy', '') ?? '',
      use_system_proxy: readBoolean(
        httpRaw,
        'use_system_proxy',
        defaults.http.use_system_proxy
      ),
      user_agent: readString(httpRaw, 'user_agent', '') ?? '',
      timeout_secs: requireNumber(httpRaw, 'timeout_secs', defaults.http.timeout_secs!),
      connect_timeout_secs: requireNumber(
        httpRaw,
        'connect_timeout_secs',
        defaults.http.connect_timeout_secs!
      ),
      read_timeout_secs: requireNumber(
        httpRaw,
        'read_timeout_secs',
        defaults.http.read_timeout_secs!
      ),
      follow_redirects: readBoolean(
        httpRaw,
        'follow_redirects',
        defaults.http.follow_redirects
      ),
      http_version:
        httpRaw.http_version === 'http1_only' || httpRaw.http_version === 'http2_only'
          ? httpRaw.http_version
          : 'auto',
      params: paramsToRows(httpRaw.params),
      force_ipv4: readBoolean(httpRaw, 'force_ipv4', defaults.http.force_ipv4),
      force_ipv6: readBoolean(httpRaw, 'force_ipv6', defaults.http.force_ipv6)
    }
  };
}

export function engineConfigToFormValues(config?: EngineConfigResponse): EngineFormValues {
  if (!config) {
    return {
      name: '',
      scopeKind: 'global',
      scopeRef: '',
      config: createDefaultEngineConfigFormValues()
    };
  }
  return {
    name: config.name,
    scopeKind: config.scopeKind,
    scopeRef: config.scopeRef || '',
    config: readEngineConfig(config.config)
  };
}

function requireInt(
  value: number | null | undefined,
  label: string,
  min: number,
  max?: number
): JsonBuildResult<number> {
  if (
    typeof value !== 'number' ||
    !Number.isInteger(value) ||
    value < min ||
    (max !== undefined && value > max)
  ) {
    const range = max === undefined ? `不小于 ${min}` : `${min} 到 ${max}`;
    return { ok: false, error: `${label}必须是${range}的整数` };
  }
  return { ok: true, value };
}

function optionalPositiveInt(
  value: number | null | undefined,
  label: string
): JsonBuildResult<number | null> {
  if (value === null || value === undefined) {
    return { ok: true, value: null };
  }
  if (!Number.isInteger(value) || value < 1) {
    return { ok: false, error: `${label}必须是大于 0 的整数或留空` };
  }
  return { ok: true, value };
}

function requireEnum<T extends string>(
  value: string,
  allowed: readonly T[],
  label: string
): JsonBuildResult<T> {
  if (!allowed.includes(value as T)) {
    return { ok: false, error: `${label}无效` };
  }
  return { ok: true, value: value as T };
}

function trimmedStringArray(values: string[] | undefined): string[] {
  return (values ?? []).map((item) => item.trim()).filter((item) => item.length > 0);
}

function rowsToMap(
  rows: KeyValueRowFormValue[] | undefined,
  label: string,
  options: { keyPattern?: RegExp; keyError?: string; forbidEquals?: boolean } = {}
): JsonBuildResult<Record<string, string>> {
  const result: Record<string, string> = {};
  const seen = new Set<string>();
  for (const row of rows ?? []) {
    const key = (row.key ?? '').trim();
    const value = row.value === undefined || row.value === null ? '' : String(row.value);
    if (!key && value.length === 0) {
      continue;
    }
    if (!key) {
      return { ok: false, error: `${label}的键不能为空` };
    }
    if (options.forbidEquals && key.includes('=')) {
      return { ok: false, error: `${label}“${key}”不能包含等号` };
    }
    if (options.keyPattern && !options.keyPattern.test(key)) {
      return { ok: false, error: options.keyError ?? `${label}“${key}”名称无效` };
    }
    if (seen.has(key)) {
      return { ok: false, error: `${label}“${key}”重复` };
    }
    seen.add(key);
    result[key] = value;
  }
  return { ok: true, value: result };
}

function rowsToParams(
  rows: KeyValueRowFormValue[] | undefined
): JsonBuildResult<Array<[string, string]>> {
  const result: Array<[string, string]> = [];
  const seen = new Set<string>();
  for (const row of rows ?? []) {
    const key = (row.key ?? '').trim();
    const value = row.value === undefined || row.value === null ? '' : String(row.value);
    if (!key && value.length === 0) {
      continue;
    }
    if (!key) {
      return { ok: false, error: '查询参数的名称不能为空' };
    }
    if (/[\x00-\x1f\x7f&=?]/.test(key)) {
      return { ok: false, error: `查询参数名称“${key}”包含无效字符` };
    }
    if (/[\x00-\x1f\x7f]/.test(value)) {
      return { ok: false, error: `查询参数“${key}”的值包含控制字符` };
    }
    if (seen.has(key)) {
      return { ok: false, error: `查询参数“${key}”重复` };
    }
    seen.add(key);
    result.push([key, value]);
  }
  return { ok: true, value: result };
}

function validateHeaderRows(
  rows: KeyValueRowFormValue[] | undefined,
  label: string
): JsonBuildResult<Record<string, string>> {
  const result: Record<string, string> = {};
  const seen = new Set<string>();
  for (const row of rows ?? []) {
    const name = (row.key ?? '').trim();
    const value = row.value === undefined || row.value === null ? '' : String(row.value);
    if (!name && value.length === 0) {
      continue;
    }
    if (!name) {
      return { ok: false, error: `${label}名称不能为空` };
    }
    if (!/^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/.test(name)) {
      return { ok: false, error: `${label}“${name}”名称无效` };
    }
    if (/[\x00-\x1f\x7f]/.test(value)) {
      return { ok: false, error: `${label}“${name}”的值包含控制字符` };
    }
    const lower = name.toLowerCase();
    if (seen.has(lower)) {
      return { ok: false, error: `${label}“${name}”重复` };
    }
    seen.add(lower);
    result[name] = value;
  }
  return { ok: true, value: result };
}

function validateKeySpecs(specs: string[]): JsonBuildResult<string[]> {
  const cleaned = trimmedStringArray(specs);
  for (const spec of cleaned) {
    if (/[\x00-\x1f\x7f]/.test(spec)) {
      return { ok: false, error: 'DRM 密钥规格包含控制字符' };
    }
    const parts = spec.split(':');
    if (parts.length === 1) {
      if (!/^[0-9a-fA-F]{32}$/.test(parts[0])) {
        return {
          ok: false,
          error: 'DRM 密钥规格必须是 KID:KEY、*:KEY 或 32 位十六进制 KEY'
        };
      }
    } else if (parts.length === 2) {
      const kid = parts[0].trim();
      const key = parts[1].trim();
      const kidNormalized = kid.replace(/^0x/i, '').replace(/-/g, '');
      const kidValid = kid === '*' || /^[0-9a-fA-F]{32}$/.test(kidNormalized);
      if (!kidValid || !/^[0-9a-fA-F]{32}$/.test(key)) {
        return {
          ok: false,
          error: 'DRM 密钥规格必须是 KID:KEY、*:KEY 或 32 位十六进制 KEY'
        };
      }
    } else {
      return {
        ok: false,
        error: 'DRM 密钥规格必须是 KID:KEY、*:KEY 或 32 位十六进制 KEY'
      };
    }
  }
  return { ok: true, value: cleaned };
}

export function engineConfigFormToValue(
  form: EngineConfigFormValues
): JsonBuildResult<Record<string, unknown>> {
  const kind = requireEnum(form.kind, ['mesio', 'ffmpeg'] as const, '引擎类型');
  if (!kind.ok) return kind;
  const protocol = requireEnum(
    form.protocol,
    ['auto', 'hls', 'flv', 'dash'] as const,
    '协议'
  );
  if (!protocol.ok) return protocol;

  const mesio = form.mesio;
  const mesioFields: Array<[string, number | null, number, number?]> = [
    ['channel_size', mesio.channel_size, 1],
    ['flv_buffer_size_bytes', mesio.flv_buffer_size_bytes, 1],
    ['hls_concurrency', mesio.hls_concurrency, 1],
    ['hls_playlist_fetch_timeout_secs', mesio.hls_playlist_fetch_timeout_secs, 1],
    ['hls_playlist_refresh_interval_secs', mesio.hls_playlist_refresh_interval_secs, 1],
    ['hls_playlist_retries', mesio.hls_playlist_retries, 0],
    ['hls_segment_timeout_secs', mesio.hls_segment_timeout_secs, 1],
    ['hls_segment_retries', mesio.hls_segment_retries, 0],
    ['dash_concurrency', mesio.dash_concurrency, 1],
    ['dash_manifest_timeout_secs', mesio.dash_manifest_timeout_secs, 1],
    ['dash_min_refresh_interval_secs', mesio.dash_min_refresh_interval_secs, 1],
    ['dash_manifest_retries', mesio.dash_manifest_retries, 0],
    ['dash_segment_timeout_secs', mesio.dash_segment_timeout_secs, 1],
    ['dash_segment_retries', mesio.dash_segment_retries, 0],
    ['retry_delay_base_ms', mesio.retry_delay_base_ms, 0],
    ['max_retry_delay_ms', mesio.max_retry_delay_ms, 0]
  ];
  const mesioValues: Record<string, number> = {};
  for (const [key, value, min] of mesioFields) {
    const built = requireInt(value, `Mesio ${key}`, min);
    if (!built.ok) return built;
    mesioValues[key] = built.value;
  }
  const flvStall = optionalPositiveInt(
    mesio.flv_media_stall_timeout_secs,
    'Mesio FLV 停滞超时'
  );
  if (!flvStall.ok) return flvStall;
  const hlsRetryDeadline = optionalPositiveInt(
    mesio.hls_segment_retry_deadline_secs,
    'Mesio HLS 重试截止时间'
  );
  if (!hlsRetryDeadline.ok) return hlsRetryDeadline;
  const hlsMaxStall = optionalPositiveInt(mesio.hls_max_stall_secs, 'Mesio HLS 最大停滞时间');
  if (!hlsMaxStall.ok) return hlsMaxStall;
  if (!mesio.dash_include_video && !mesio.dash_include_audio) {
    return { ok: false, error: 'DASH 录制至少需要包含视频或音频轨道之一' };
  }
  const audioLanguage = mesio.dash_audio_language.trim();
  if (
    audioLanguage &&
    !audioLanguage
      .split('-')
      .every((part) => part.length >= 1 && part.length <= 8 && /^[A-Za-z0-9]+$/.test(part))
  ) {
    return { ok: false, error: 'DASH 音频语言必须是类似 en 或 pt-BR 的语言标签' };
  }
  if (mesioValues.max_retry_delay_ms < mesioValues.retry_delay_base_ms) {
    return { ok: false, error: '最大重试退避延迟不能小于基础重试延迟' };
  }
  const mesioOutput: Record<string, unknown> = {
    channel_size: mesioValues.channel_size,
    flv_buffer_size_bytes: mesioValues.flv_buffer_size_bytes,
    flv_media_stall_timeout_secs: flvStall.value,
    hls_concurrency: mesioValues.hls_concurrency,
    hls_playlist_fetch_timeout_secs: mesioValues.hls_playlist_fetch_timeout_secs,
    hls_playlist_refresh_interval_secs: mesioValues.hls_playlist_refresh_interval_secs,
    hls_playlist_retries: mesioValues.hls_playlist_retries,
    hls_segment_timeout_secs: mesioValues.hls_segment_timeout_secs,
    hls_segment_retries: mesioValues.hls_segment_retries,
    hls_segment_retry_deadline_secs: hlsRetryDeadline.value,
    hls_max_stall_secs: hlsMaxStall.value,
    dash_concurrency: mesioValues.dash_concurrency,
    dash_manifest_timeout_secs: mesioValues.dash_manifest_timeout_secs,
    dash_min_refresh_interval_secs: mesioValues.dash_min_refresh_interval_secs,
    dash_manifest_retries: mesioValues.dash_manifest_retries,
    dash_segment_timeout_secs: mesioValues.dash_segment_timeout_secs,
    dash_segment_retries: mesioValues.dash_segment_retries,
    dash_include_video: mesio.dash_include_video,
    dash_include_audio: mesio.dash_include_audio,
    dash_audio_language: audioLanguage || null,
    retry_delay_base_ms: mesioValues.retry_delay_base_ms,
    max_retry_delay_ms: mesioValues.max_retry_delay_ms
  };

  const ffmpeg = form.ffmpeg;
  const inputOptions = rowsToMap(ffmpeg.input_options, 'FFmpeg 输入选项', {
    forbidEquals: true,
    keyPattern: /^[^\x00-\x1f\x7f]+$/,
    keyError: 'FFmpeg 输入选项名称包含控制字符'
  });
  if (!inputOptions.ok) return inputOptions;
  for (const [key, value] of Object.entries(inputOptions.value)) {
    if (key.trim().length === 0 || /[\x00-\x1f\x7f=]/.test(key) || /[\x00-\x1f\x7f]/.test(value)) {
      return { ok: false, error: `FFmpeg 输入选项“${key}”无效` };
    }
  }
  const extraInputArgs = (ffmpeg.extra_input_args ?? [])
    .map((item) => item.trim())
    .filter((item) => item.length > 0);
  for (const arg of extraInputArgs) {
    if (/[\x00\r\n]/.test(arg)) {
      return { ok: false, error: 'FFmpeg 额外输入参数不能包含 NUL 或换行' };
    }
  }
  const probeSize = requireInt(ffmpeg.probe_size_bytes, 'FFmpeg 探测大小', 1);
  if (!probeSize.ok) return probeSize;
  const analyzeDuration = requireInt(ffmpeg.analyze_duration_us, 'FFmpeg 分析时长', 1);
  if (!analyzeDuration.ok) return analyzeDuration;
  const reconnectDelay = requireInt(ffmpeg.reconnect_delay_secs, 'FFmpeg 重连延迟', 0);
  if (!reconnectDelay.ok) return reconnectDelay;
  if (ffmpeg.reconnect && reconnectDelay.value === 0) {
    return { ok: false, error: '启用重连时 FFmpeg 重连延迟必须大于 0' };
  }
  const maxReconnectRetries = requireInt(ffmpeg.max_reconnect_retries, 'FFmpeg 最大重连次数', 0);
  if (!maxReconnectRetries.ok) return maxReconnectRetries;
  const rwTimeout = requireInt(ffmpeg.rw_timeout_secs, 'FFmpeg 读写超时', 1);
  if (!rwTimeout.ok) return rwTimeout;
  const maxMuxingQueue = requireInt(ffmpeg.max_muxing_queue_size, 'FFmpeg 混流队列大小', 1);
  if (!maxMuxingQueue.ok) return maxMuxingQueue;
  const ffmpegOutput: Record<string, unknown> = {
    input_options: inputOptions.value,
    extra_input_args: extraInputArgs,
    probe_size_bytes: probeSize.value,
    analyze_duration_us: analyzeDuration.value,
    reconnect: ffmpeg.reconnect,
    reconnect_delay_secs: reconnectDelay.value,
    max_reconnect_retries: maxReconnectRetries.value,
    rw_timeout_secs: rwTimeout.value,
    max_muxing_queue_size: maxMuxingQueue.value
  };

  const fix = form.fix;
  const flv = fix.flv;
  const duplicateWindowTags = requireInt(flv.duplicate_window_tags, 'FLV 去重窗口（标签数）', 0);
  if (!duplicateWindowTags.ok) return duplicateWindowTags;
  const duplicateWindowBytes = requireInt(flv.duplicate_window_bytes, 'FLV 去重窗口（字节）', 0);
  if (!duplicateWindowBytes.ok) return duplicateWindowBytes;
  if (
    flv.duplicate_tag_filtering &&
    (duplicateWindowTags.value === 0 || duplicateWindowBytes.value === 0)
  ) {
    return { ok: false, error: '启用 FLV 重复标签过滤时去重窗口必须大于 0' };
  }
  const backjumpThreshold = requireInt(
    flv.replay_backjump_threshold_ms,
    'FLV 时间回退阈值',
    0
  );
  if (!backjumpThreshold.ok) return backjumpThreshold;
  if (flv.replay_offset_matching && backjumpThreshold.value === 0) {
    return { ok: false, error: '启用 FLV 回放偏移匹配时回退阈值必须大于 0' };
  }
  const repairStrategy = requireEnum(
    flv.repair_strategy,
    ['relaxed', 'strict'] as const,
    'FLV 时间戳修复策略'
  );
  if (!repairStrategy.ok) return repairStrategy;
  const sequenceHeaderMode = requireEnum(
    flv.sequence_header_change_mode,
    ['crc32', 'semantic_signature'] as const,
    '序列头变化检测模式'
  );
  if (!sequenceHeaderMode.ok) return sequenceHeaderMode;
  const continuityMode = requireEnum(
    flv.continuity_mode,
    ['continuous', 'reset'] as const,
    '时间轴连续性模式'
  );
  if (!continuityMode.ok) return continuityMode;
  const fixOutput = {
    enabled: fix.enabled,
    flv: {
      duplicate_tag_filtering: flv.duplicate_tag_filtering,
      duplicate_window_tags: duplicateWindowTags.value,
      duplicate_window_bytes: duplicateWindowBytes.value,
      replay_backjump_threshold_ms: backjumpThreshold.value,
      replay_offset_matching: flv.replay_offset_matching,
      drop_duplicate_sequence_headers: flv.drop_duplicate_sequence_headers,
      repair_strategy: repairStrategy.value,
      sequence_header_change_mode: sequenceHeaderMode.value,
      continuity_mode: continuityMode.value,
      keyframe_index: flv.keyframe_index
    },
    hls: {
      defragment: fix.hls.defragment,
      split_segments: fix.hls.split_segments,
      segment_limiter: fix.hls.segment_limiter
    },
    mp4: {
      validate_fragments: fix.mp4.validate_fragments,
      recover_truncated: fix.mp4.recover_truncated
    }
  };

  const drm = form.drm;
  let drmOutput: Record<string, unknown>;
  if (drm.kind === 'static') {
    const keySpecs = validateKeySpecs(drm.static.key_specs);
    if (!keySpecs.ok) return keySpecs;
    const keyFile = drm.static.key_file.trim();
    if (keySpecs.value.length === 0 && !keyFile) {
      return { ok: false, error: '静态 DRM 密钥模式需要至少一个密钥规格或密钥文件' };
    }
    drmOutput = {
      kind: 'static',
      key_specs: keySpecs.value,
      key_file: keyFile || null
    };
  } else if (drm.kind === 'http') {
    const url = drm.http.url.trim();
    if (
      !/^https?:\/\//i.test(url) ||
      /[\s\x00-\x1f\x7f]/.test(url)
    ) {
      return { ok: false, error: 'DRM 密钥服务地址必须是 http(s) URL 且不含空白' };
    }
    const headers = validateHeaderRows(drm.http.headers, 'DRM 请求头');
    if (!headers.ok) return headers;
    const timeout = requireInt(drm.http.timeout_secs, 'DRM 请求超时', 1);
    if (!timeout.ok) return timeout;
    drmOutput = {
      kind: 'http',
      url,
      headers: headers.value,
      timeout_secs: timeout.value
    };
  } else {
    drmOutput = { kind: 'disabled' };
  }

  const cdn = form.cdn;
  const preferredHosts = trimmedStringArray(cdn.preferred_hosts);
  const blacklistedHosts = trimmedStringArray(cdn.blacklisted_hosts);
  for (const rule of [...preferredHosts, ...blacklistedHosts]) {
    if (/[\s\x00-\x1f\x7f]/.test(rule)) {
      return { ok: false, error: `CDN 主机规则“${rule}”不能包含空白或控制字符` };
    }
  }
  const comparisonTimeout = requireInt(cdn.comparison_timeout_secs, 'CDN 比较超时', 0);
  if (!comparisonTimeout.ok) return comparisonTimeout;
  const comparisonSampleBytes = requireInt(cdn.comparison_sample_bytes, 'CDN 比较采样大小', 0);
  if (!comparisonSampleBytes.ok) return comparisonSampleBytes;
  if (cdn.compare_sources && (comparisonTimeout.value === 0 || comparisonSampleBytes.value === 0)) {
    return { ok: false, error: '启用 CDN 候选比较时比较超时与采样大小必须大于 0' };
  }
  const candidateUrls = trimmedStringArray(cdn.candidate_urls);
  for (const url of candidateUrls) {
    if (!/^https?:\/\//i.test(url) || /[\s\x00-\x1f\x7f]/.test(url)) {
      return { ok: false, error: `CDN 候选地址“${url}”必须是 http(s) URL` };
    }
  }
  const maxSources = requireInt(cdn.max_sources, 'CDN 最大候选数', 0);
  if (!maxSources.ok) return maxSources;
  const cdnOutput = {
    preferred_hosts: preferredHosts,
    blacklisted_hosts: blacklistedHosts,
    compare_sources: cdn.compare_sources,
    comparison_timeout_secs: comparisonTimeout.value,
    comparison_sample_bytes: comparisonSampleBytes.value,
    failover_enabled: cdn.failover_enabled,
    candidate_urls: candidateUrls,
    max_sources: maxSources.value
  };

  const refresh = form.url_refresh;
  const leadSecs = requireInt(refresh.lead_secs, 'URL 刷新提前量', 0);
  if (!leadSecs.ok) return leadSecs;
  const retryInterval = requireInt(refresh.retry_interval_secs, 'URL 刷新重试间隔', 0);
  if (!retryInterval.ok) return retryInterval;
  const maxRefreshAttempts = requireInt(refresh.max_attempts, 'URL 刷新最大尝试次数', 0);
  if (!maxRefreshAttempts.ok) return maxRefreshAttempts;
  if (
    refresh.enabled &&
    (leadSecs.value === 0 || retryInterval.value === 0 || maxRefreshAttempts.value === 0)
  ) {
    return { ok: false, error: '启用 URL 刷新时提前量、重试间隔与最大尝试次数必须大于 0' };
  }
  const refreshOutput = {
    enabled: refresh.enabled,
    lead_secs: leadSecs.value,
    retry_interval_secs: retryInterval.value,
    max_attempts: maxRefreshAttempts.value
  };

  const split = form.split;
  const maxFileSize = requireInt(split.max_file_size_bytes, '分片最大文件大小', 0);
  if (!maxFileSize.ok) return maxFileSize;
  const maxDuration = optionalPositiveInt(split.max_duration_secs, '分片最大时长');
  if (!maxDuration.ok) return maxDuration;
  const splitOutput = {
    enabled: split.enabled,
    max_file_size_bytes: maxFileSize.value,
    max_duration_secs: maxDuration.value,
    lossless: split.lossless,
    split_on_title_change: split.split_on_title_change,
    manual_split_enabled: split.manual_split_enabled
  };

  const output = form.output;
  const template = output.template.trim();
  if (!template) {
    return { ok: false, error: '输出路径模板不能为空' };
  }
  if (
    template.startsWith('/') ||
    template.startsWith('\\') ||
    /[\x00-\x1f\x7f\\]/.test(template)
  ) {
    return { ok: false, error: '输出路径模板必须是相对路径且不能包含控制字符或反斜杠' };
  }
  if (template.split('/').some((segment) => segment.length === 0 || segment === '.' || segment === '..')) {
    return { ok: false, error: '输出路径模板不能包含空路径段或 ..' };
  }
  const maxSegmentChars = requireInt(output.max_segment_chars, '模板路径段最大长度', 8, 255);
  if (!maxSegmentChars.ok) return maxSegmentChars;
  const outputOutput = {
    template,
    sanitize: output.sanitize,
    max_segment_chars: maxSegmentChars.value
  };

  const http = form.http;
  const headers = validateHeaderRows(http.headers, 'HTTP 请求头');
  if (!headers.ok) return headers;
  const cookies = http.cookies.trim();
  if (cookies && /[\x00-\x1f\x7f]/.test(cookies)) {
    return { ok: false, error: 'Cookie 包含控制字符' };
  }
  const proxy = http.proxy.trim();
  if (proxy && /[\s\x00-\x1f\x7f]/.test(proxy)) {
    return { ok: false, error: 'HTTP 代理地址不能包含空白或控制字符' };
  }
  const userAgent = http.user_agent.trim();
  if (userAgent && /[\x00-\x1f\x7f]/.test(userAgent)) {
    return { ok: false, error: 'User-Agent 包含控制字符' };
  }
  const timeoutSecs = requireInt(http.timeout_secs, 'HTTP 总超时', 0);
  if (!timeoutSecs.ok) return timeoutSecs;
  const connectTimeout = requireInt(http.connect_timeout_secs, 'HTTP 连接超时', 1);
  if (!connectTimeout.ok) return connectTimeout;
  const readTimeout = requireInt(http.read_timeout_secs, 'HTTP 读取超时', 1);
  if (!readTimeout.ok) return readTimeout;
  if (http.force_ipv4 && http.force_ipv6) {
    return { ok: false, error: '不能同时强制使用 IPv4 与 IPv6' };
  }
  const httpVersion = requireEnum(
    http.http_version,
    ['auto', 'http1_only', 'http2_only'] as const,
    'HTTP 版本偏好'
  );
  if (!httpVersion.ok) return httpVersion;
  const params = rowsToParams(http.params);
  if (!params.ok) return params;
  const httpOutput = {
    headers: headers.value,
    cookies: cookies || null,
    proxy: proxy || null,
    use_system_proxy: http.use_system_proxy,
    user_agent: userAgent || null,
    timeout_secs: timeoutSecs.value,
    connect_timeout_secs: connectTimeout.value,
    read_timeout_secs: readTimeout.value,
    follow_redirects: http.follow_redirects,
    http_version: httpVersion.value,
    params: params.value,
    force_ipv4: http.force_ipv4,
    force_ipv6: http.force_ipv6
  };

  return {
    ok: true,
    value: {
      kind: kind.value,
      protocol: protocol.value,
      mesio: mesioOutput,
      ffmpeg: ffmpegOutput,
      fix: fixOutput,
      raw_mode: form.raw_mode,
      drm: drmOutput,
      cdn: cdnOutput,
      url_refresh: refreshOutput,
      split: splitOutput,
      output: outputOutput,
      http: httpOutput
    }
  };
}

export function engineFormToRequest(values: EngineFormValues): JsonBuildResult<EngineConfigRequest> {
  const name = values.name.trim();
  if (!name) {
    return { ok: false, error: '请输入配置档案名称' };
  }
  if (name.length > 200) {
    return { ok: false, error: '配置档案名称不能超过 200 个字符' };
  }
  const scopeKind = values.scopeKind.trim();
  if (!SCOPE_KIND_OPTIONS.some((option) => option.value === scopeKind)) {
    return { ok: false, error: '请选择有效的生效范围' };
  }
  const scopeRef = values.scopeRef?.trim();
  if (scopeRequiresReference(scopeKind) && !scopeRef) {
    return { ok: false, error: '该生效范围需要填写引用值' };
  }
  const config = engineConfigFormToValue(values.config);
  if (!config.ok) {
    return config;
  }
  return {
    ok: true,
    value: {
      name,
      scopeKind,
      scopeRef: scopeRequiresReference(scopeKind) ? (scopeRef ?? null) : null,
      config: config.value
    }
  };
}
