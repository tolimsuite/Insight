import type { DirectDownloadCreateRequest, DirectDownloadJobResponse } from '@insight/api-client';

import { isJsonObject, splitLines } from '@/utils/json';
import type { JsonBuildResult } from '@/utils/json';

export const PROTOCOL_OPTIONS = [
  { label: '自动探测（auto）', value: 'auto' },
  { label: 'HLS（hls）', value: 'hls' },
  { label: 'HTTP-FLV（flv）', value: 'flv' },
  { label: 'MPEG-DASH（dash）', value: 'dash' }
];

export const ENGINE_OPTIONS = [
  { label: 'Mesio', value: 'mesio' },
  { label: 'FFmpeg', value: 'ffmpeg' }
];

export const RAW_MODE_OPTIONS = [
  { label: '开启原始模式', value: 'true' },
  { label: '关闭原始模式', value: 'false' }
];

export type DownloadStatus = 'queued' | 'probing' | 'running' | 'completed' | 'failed' | 'cancelled';

export interface StatusTag {
  label: string;
  color: string;
}

export function downloadStatusTag(status: string): StatusTag {
  switch (status) {
    case 'queued':
      return { label: '排队中', color: 'default' };
    case 'probing':
      return { label: '探测中', color: 'processing' };
    case 'running':
      return { label: '下载中', color: 'processing' };
    case 'completed':
      return { label: '已完成', color: 'success' };
    case 'failed':
      return { label: '失败', color: 'error' };
    case 'cancelled':
      return { label: '已取消', color: 'warning' };
    default:
      return { label: status || '未知', color: 'default' };
  }
}

export function isActiveDownloadStatus(status: string): boolean {
  return status === 'queued' || status === 'probing' || status === 'running';
}

export function isTerminalDownloadStatus(status: string): boolean {
  return status === 'completed' || status === 'failed' || status === 'cancelled';
}

export function canCancelDownload(status: string): boolean {
  return isActiveDownloadStatus(status);
}

export function canRetryDownload(status: string): boolean {
  return isTerminalDownloadStatus(status);
}

export function hasActiveDownloads(jobs: DirectDownloadJobResponse[]): boolean {
  return jobs.some((job) => isActiveDownloadStatus(job.status));
}

export interface HeaderFormRow {
  key?: string;
  value?: string;
}

export interface DirectDownloadFormValues {
  url: string;
  protocol?: string;
  engine?: string;
  alternateUrls?: string;
  refreshUrl?: string;
  streamer?: string;
  title?: string;
  platform?: string;
  template?: string;
  outputTemplate?: string;
  headers?: HeaderFormRow[];
  cookies?: string;
  proxy?: string;
  maxRetries?: number | null;
  rawMode?: string;
}

export const DEFAULT_DOWNLOAD_FORM_VALUES: DirectDownloadFormValues = {
  url: '',
  protocol: '',
  engine: '',
  alternateUrls: '',
  refreshUrl: '',
  streamer: '',
  title: '',
  platform: '',
  template: '',
  outputTemplate: '',
  headers: [],
  cookies: '',
  proxy: '',
  maxRetries: 2,
  rawMode: ''
};

function trimmedOrNull(value: string | undefined): string | null {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

export function directDownloadFormToRequest(
  values: DirectDownloadFormValues
): JsonBuildResult<DirectDownloadCreateRequest> {
  const url = values.url.trim();
  if (!url) {
    return { ok: false, error: '请输入下载链接' };
  }
  const headers: { [key: string]: string } = {};
  const seenHeaderNames = new Set<string>();
  for (const row of values.headers ?? []) {
    const key = (row.key ?? '').trim();
    const value = row.value === undefined || row.value === null ? '' : String(row.value);
    if (!key && value.length === 0) {
      continue;
    }
    if (!key) {
      return { ok: false, error: '请求头名称不能为空' };
    }
    if (/[\x00-\x1f\x7f]/.test(value)) {
      return { ok: false, error: `请求头“${key}”的值包含控制字符` };
    }
    const lower = key.toLowerCase();
    if (seenHeaderNames.has(lower)) {
      return { ok: false, error: `请求头“${key}”重复` };
    }
    seenHeaderNames.add(lower);
    headers[key] = value;
  }
  const maxRetries = values.maxRetries ?? 2;
  if (!Number.isInteger(maxRetries) || maxRetries < 0 || maxRetries > 100) {
    return { ok: false, error: '最大重试次数必须是 0 到 100 之间的整数' };
  }
  const rawMode =
    values.rawMode === 'true' ? true : values.rawMode === 'false' ? false : null;
  return {
    ok: true,
    value: {
      url,
      protocol: trimmedOrNull(values.protocol),
      engine: trimmedOrNull(values.engine),
      alternateUrls: splitLines(values.alternateUrls),
      refreshUrl: trimmedOrNull(values.refreshUrl),
      streamer: trimmedOrNull(values.streamer),
      title: trimmedOrNull(values.title),
      platform: trimmedOrNull(values.platform),
      template: trimmedOrNull(values.template),
      outputTemplate: trimmedOrNull(values.outputTemplate),
      headers,
      cookies: trimmedOrNull(values.cookies),
      proxy: trimmedOrNull(values.proxy),
      maxRetries,
      rawMode
    }
  };
}

export interface DownloadProgressSummary {
  percent?: number;
  text: string;
}

function readNumber(record: Record<string, unknown>, key: string): number | undefined {
  const value = record[key];
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : undefined;
}

export function formatBytes(value: number): string {
  if (!Number.isFinite(value) || value < 0) {
    return '—';
  }
  if (value < 1024) {
    return `${Math.round(value)} B`;
  }
  const units = ['KB', 'MB', 'GB', 'TB'];
  let size = value / 1024;
  let unitIndex = 0;
  while (size >= 1024 && unitIndex < units.length - 1) {
    size /= 1024;
    unitIndex += 1;
  }
  return `${size.toFixed(size >= 100 ? 0 : size >= 10 ? 1 : 2)} ${units[unitIndex]}`;
}

export function summarizeDownloadProgress(
  progress: object | null | undefined
): DownloadProgressSummary {
  if (!isJsonObject(progress)) {
    return { text: '—' };
  }
  const bytesDownloaded = readNumber(progress, 'bytes_downloaded') ?? 0;
  const totalBytes = readNumber(progress, 'total_bytes');
  const segmentsCompleted = readNumber(progress, 'segments_completed') ?? 0;
  const segmentsTotal = readNumber(progress, 'segments_total');
  const bytesPerSecond = readNumber(progress, 'bytes_per_second');

  let percent: number | undefined;
  if (totalBytes !== undefined && totalBytes > 0) {
    percent = Math.min(100, Math.max(0, (bytesDownloaded / totalBytes) * 100));
  } else if (segmentsTotal !== undefined && segmentsTotal > 0) {
    percent = Math.min(100, Math.max(0, (segmentsCompleted / segmentsTotal) * 100));
  }

  const parts: string[] = [];
  if (totalBytes !== undefined && totalBytes > 0) {
    parts.push(`${formatBytes(bytesDownloaded)} / ${formatBytes(totalBytes)}`);
  } else if (bytesDownloaded > 0) {
    parts.push(formatBytes(bytesDownloaded));
  }
  if (segmentsTotal !== undefined && segmentsTotal > 0) {
    parts.push(`${Math.round(segmentsCompleted)}/${Math.round(segmentsTotal)} 分段`);
  } else if (segmentsCompleted > 0) {
    parts.push(`${Math.round(segmentsCompleted)} 分段`);
  }
  if (bytesPerSecond !== undefined && bytesPerSecond > 0) {
    parts.push(`${formatBytes(bytesPerSecond)}/s`);
  }
  return {
    percent,
    text: parts.length > 0 ? parts.join(' · ') : '—'
  };
}

export function downloadJobUrl(request: object | null | undefined): string | undefined {
  if (!isJsonObject(request)) {
    return undefined;
  }
  return typeof request.url === 'string' && request.url.trim() ? request.url : undefined;
}
