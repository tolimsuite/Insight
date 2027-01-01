import type {
  DanmakuMessageResponse,
  RecordingRunResponse,
  RecordingSegmentResponse,
  ViewerHeatBucketResponse
} from '@insight/api-client';

export const RUN_STATUS_LABEL: Record<string, string> = {
  running: '录制中',
  completed: '已完成',
  failed: '失败',
  interrupted: '已中断'
};

export const RUN_STATUS_COLOR: Record<string, string> = {
  running: 'processing',
  completed: 'success',
  failed: 'error',
  interrupted: 'warning'
};

export interface PlayableRange {
  startMs: number;
  endMs: number;
}

export interface RecordingTimelineModel {
  startMs: number;
  endMs: number;
  ranges: PlayableRange[];
  ticks: number[];
}

const CLOCK_FORMATTER = new Intl.DateTimeFormat('zh-CN', {
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
  hour12: false
});

const SHORT_DATE_TIME_FORMATTER = new Intl.DateTimeFormat('zh-CN', {
  month: '2-digit',
  day: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  hour12: false
});

function parseTimestamp(value: string | null | undefined): number | undefined {
  if (!value) {
    return undefined;
  }
  const timestamp = Date.parse(value);
  return Number.isNaN(timestamp) ? undefined : timestamp;
}

function pad2(value: number): string {
  return String(value).padStart(2, '0');
}

export function formatClockTime(value: string | null | undefined): string {
  const timestamp = parseTimestamp(value);
  return timestamp === undefined ? '—' : formatClockTimeMs(timestamp);
}

export function formatClockTimeMs(timestamp: number | null | undefined): string {
  if (timestamp === null || timestamp === undefined || !Number.isFinite(timestamp)) {
    return '—';
  }
  return CLOCK_FORMATTER.format(timestamp);
}

export function formatShortDateTime(value: string | null | undefined): string {
  const timestamp = parseTimestamp(value);
  return timestamp === undefined ? '—' : SHORT_DATE_TIME_FORMATTER.format(timestamp);
}

export function recordingDurationSeconds(
  run: Pick<RecordingRunResponse, 'startedAt' | 'endedAt'>,
  now = Date.now()
): number | undefined {
  const startedAt = parseTimestamp(run.startedAt);
  const endedAt = run.endedAt ? parseTimestamp(run.endedAt) : now;
  if (startedAt === undefined || endedAt === undefined || endedAt < startedAt) {
    return undefined;
  }
  return Math.round((endedAt - startedAt) / 1000);
}

export function nextPlayableSegmentId(
  segments: RecordingSegmentResponse[],
  currentId: string | undefined
): string | undefined {
  const currentIndex = segments.findIndex((segment) => segment.id === currentId);
  return segments.slice(currentIndex + 1).find((segment) => segment.status === 'ready')?.id;
}

export function dateKeyOf(value: string | number | null | undefined): string | undefined {
  if (value === null || value === undefined) {
    return undefined;
  }
  const timestamp = typeof value === 'number' ? value : parseTimestamp(value);
  if (timestamp === undefined || !Number.isFinite(timestamp)) {
    return undefined;
  }
  const date = new Date(timestamp);
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}

export function dayBounds(dateKey: string): { startMs: number; endMs: number } | undefined {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(dateKey);
  if (!match) {
    return undefined;
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const start = new Date(year, month - 1, day);
  if (start.getFullYear() !== year || start.getMonth() !== month - 1 || start.getDate() !== day) {
    return undefined;
  }
  return {
    startMs: start.getTime(),
    endMs: new Date(year, month - 1, day + 1).getTime()
  };
}

export function formatDateKeyLabel(dateKey: string, todayKey: string): string {
  if (dateKey === todayKey) {
    return `今天 · ${dateKey.slice(5)}`;
  }
  return dateKey.slice(0, 4) === todayKey.slice(0, 4) ? dateKey.slice(5) : dateKey;
}

export function recordingDates(runs: RecordingRunResponse[]): string[] {
  const dates = new Set<string>();
  for (const run of runs) {
    const started = dateKeyOf(run.startedAt);
    if (started) {
      dates.add(started);
    }
    const ended = dateKeyOf(run.endedAt);
    if (ended) {
      dates.add(ended);
    }
  }
  return [...dates].sort().reverse();
}

export function runOverlapsDay(run: RecordingRunResponse, dateKey: string): boolean {
  const bounds = dayBounds(dateKey);
  const startedAt = parseTimestamp(run.startedAt);
  if (!bounds || startedAt === undefined || startedAt >= bounds.endMs) {
    return false;
  }
  if (!run.endedAt) {
    return true;
  }
  const endedAt = parseTimestamp(run.endedAt);
  return endedAt !== undefined && endedAt >= bounds.startMs;
}

export function mergePlayableRanges(
  segments: RecordingSegmentResponse[],
  gapToleranceMs = 2_000
): PlayableRange[] {
  const ranges: PlayableRange[] = [];
  const intervals = segments
    .filter((segment) => segment.status === 'ready')
    .map((segment) => ({
      startMs: Date.parse(segment.startedAt),
      endMs: Date.parse(segment.endedAt)
    }))
    .filter((range) => Number.isFinite(range.startMs) && Number.isFinite(range.endMs))
    .filter((range) => range.endMs > range.startMs)
    .sort((left, right) => left.startMs - right.startMs);
  for (const interval of intervals) {
    const previous = ranges[ranges.length - 1];
    if (previous && interval.startMs <= previous.endMs + gapToleranceMs) {
      previous.endMs = Math.max(previous.endMs, interval.endMs);
    } else {
      ranges.push({ ...interval });
    }
  }
  return ranges;
}

export function timelineTicks(startMs: number, endMs: number, count = 5): number[] {
  if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || endMs <= startMs) {
    return [startMs];
  }
  const resolvedCount = Math.max(2, count);
  return Array.from({ length: resolvedCount }, (_, index) =>
    Math.round(startMs + ((endMs - startMs) * index) / (resolvedCount - 1))
  );
}

export function buildRecordingTimeline(
  segments: RecordingSegmentResponse[]
): RecordingTimelineModel | undefined {
  const ranges = mergePlayableRanges(segments);
  if (ranges.length === 0) {
    return undefined;
  }
  const startMs = ranges[0].startMs;
  const endMs = Math.max(...ranges.map((range) => range.endMs));
  return { startMs, endMs, ranges, ticks: timelineTicks(startMs, endMs) };
}

export function nearestPlayableSegment(
  segments: RecordingSegmentResponse[],
  timestamp: number
): RecordingSegmentResponse | undefined {
  let nearest: RecordingSegmentResponse | undefined;
  let nearestDistance = Number.POSITIVE_INFINITY;
  for (const segment of segments) {
    if (segment.status !== 'ready') {
      continue;
    }
    const startMs = Date.parse(segment.startedAt);
    const endMs = Date.parse(segment.endedAt);
    if (!Number.isFinite(startMs) || !Number.isFinite(endMs)) {
      continue;
    }
    if (timestamp >= startMs && timestamp <= endMs) {
      return segment;
    }
    const distance = timestamp < startMs ? startMs - timestamp : timestamp - endMs;
    if (distance < nearestDistance) {
      nearest = segment;
      nearestDistance = distance;
    }
  }
  return nearest;
}

export function recordingSeekOffsetSeconds(
  segment: Pick<RecordingSegmentResponse, 'startedAt' | 'endedAt' | 'status'>,
  timestampMs: number
): number {
  if (segment.status !== 'ready') {
    return 0;
  }
  const startedAt = parseTimestamp(segment.startedAt);
  const endedAt = parseTimestamp(segment.endedAt);
  if (
    startedAt === undefined ||
    endedAt === undefined ||
    timestampMs < startedAt ||
    timestampMs > endedAt
  ) {
    return 0;
  }
  const durationSeconds = Math.max(0, (endedAt - startedAt) / 1000);
  return Math.min(Math.max(0, (timestampMs - startedAt) / 1000), Math.max(0, durationSeconds - 0.05));
}

export interface ViewerAxis {
  max: number;
  ticks: number[];
}

export function niceViewerAxis(maxValue: number, maxIntervals = 4): ViewerAxis {
  const safe = Number.isFinite(maxValue) && maxValue > 0 ? maxValue : 1;
  const raw = safe / Math.max(1, maxIntervals);
  const magnitude = 10 ** Math.floor(Math.log10(raw));
  const normalized = raw / magnitude;
  const factor = normalized <= 1 ? 1 : normalized <= 2 ? 2 : normalized <= 5 ? 5 : 10;
  const step = Math.max(1, factor * magnitude);
  const max = Math.ceil(safe / step) * step;
  const ticks: number[] = [];
  for (let value = 0; value <= max; value += step) {
    ticks.push(Math.round(value));
  }
  return { max, ticks };
}

export function selectViewerPeaks(
  buckets: ViewerHeatBucketResponse[],
  limit = 3,
  minGapMs = 5 * 60_000
): ViewerHeatBucketResponse[] {
  const sorted = [...buckets].sort(
    (left, right) =>
      right.maxViewers - left.maxViewers ||
      right.averageViewers - left.averageViewers ||
      Date.parse(left.startedAt) - Date.parse(right.startedAt)
  );
  const selected: ViewerHeatBucketResponse[] = [];
  for (const bucket of sorted) {
    const startedAt = Date.parse(bucket.startedAt);
    if (!Number.isFinite(startedAt)) {
      continue;
    }
    const separated = selected.every(
      (chosen) => Math.abs(startedAt - Date.parse(chosen.startedAt)) >= minGapMs
    );
    if (separated) {
      selected.push(bucket);
      if (selected.length >= limit) {
        break;
      }
    }
  }
  return selected;
}

export function viewerBucketAt(
  buckets: ViewerHeatBucketResponse[],
  timestampMs: number
): ViewerHeatBucketResponse | undefined {
  return buckets.find((bucket) => {
    const startedAt = Date.parse(bucket.startedAt);
    const endedAt = Date.parse(bucket.endedAt);
    return (
      Number.isFinite(startedAt) &&
      Number.isFinite(endedAt) &&
      timestampMs >= startedAt &&
      timestampMs < endedAt
    );
  });
}

export function averageViewerCount(
  buckets: ViewerHeatBucketResponse[]
): number | undefined {
  let weightedTotal = 0;
  let samples = 0;
  for (const bucket of buckets) {
    if (
      !Number.isFinite(bucket.averageViewers) ||
      !Number.isFinite(bucket.sampleCount) ||
      bucket.sampleCount <= 0
    ) {
      continue;
    }
    weightedTotal += bucket.averageViewers * bucket.sampleCount;
    samples += bucket.sampleCount;
  }
  return samples > 0 ? weightedTotal / samples : undefined;
}

export function formatBytes(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value) || value < 0) {
    return '—';
  }
  if (value < 1024) {
    return `${Math.round(value)} B`;
  }
  const units = ['KB', 'MB', 'GB', 'TB'];
  let scaled = value / 1024;
  let unitIndex = 0;
  while (scaled >= 1024 && unitIndex < units.length - 1) {
    scaled /= 1024;
    unitIndex += 1;
  }
  const digits = scaled >= 100 ? 0 : scaled >= 10 ? 1 : 2;
  return `${scaled.toFixed(digits)} ${units[unitIndex]}`;
}

export const DANMAKU_KINDS = ['scroll', 'top', 'bottom', 'color', 'superchat'] as const;
export type DanmakuKind = (typeof DANMAKU_KINDS)[number];

export const DANMAKU_KIND_LABEL: Record<DanmakuKind, string> = {
  scroll: '滚动',
  top: '顶部',
  bottom: '底部',
  color: '彩色',
  superchat: '醒目留言'
};

export const DANMAKU_DISPLAY_AREAS = [0.25, 0.5, 0.75, 1] as const;
export type DanmakuDisplayArea = (typeof DANMAKU_DISPLAY_AREAS)[number];

export const DANMAKU_MERGE_WINDOW_MS = 10_000;
export const DANMAKU_MAX_ACTIVE_ITEMS = 64;
export const DANMAKU_MAX_TEXT_LENGTH = 120;

export interface DanmakuSettings {
  visible: boolean;
  opacity: number;
  fontSize: number;
  speed: number;
  area: DanmakuDisplayArea;
  blockedKinds: DanmakuKind[];
  mergeDuplicates: boolean;
  blockedKeywordsText: string;
  blockedUsernamesText: string;
  hoverPause: boolean;
  showHeatBar: boolean;
}

export const DEFAULT_DANMAKU_SETTINGS: DanmakuSettings = {
  visible: true,
  opacity: 0.9,
  fontSize: 16,
  speed: 110,
  area: 0.75,
  blockedKinds: [],
  mergeDuplicates: true,
  blockedKeywordsText: '',
  blockedUsernamesText: '',
  hoverPause: true,
  showHeatBar: true
};

function clampNumber(value: unknown, fallback: number, min: number, max: number): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

function isDanmakuKind(value: unknown): value is DanmakuKind {
  return typeof value === 'string' && (DANMAKU_KINDS as readonly string[]).includes(value);
}

export function normalizeDanmakuSettings(value: unknown): DanmakuSettings {
  const record =
    value && typeof value === 'object' ? (value as Record<string, unknown>) : {};
  const areaValue = record.area;
  const area = DANMAKU_DISPLAY_AREAS.find((candidate) => candidate === areaValue);
  const blockedKinds = Array.isArray(record.blockedKinds)
    ? [...new Set(record.blockedKinds.filter(isDanmakuKind))]
    : DEFAULT_DANMAKU_SETTINGS.blockedKinds;
  return {
    visible:
      typeof record.visible === 'boolean' ? record.visible : DEFAULT_DANMAKU_SETTINGS.visible,
    opacity: clampNumber(
      record.opacity,
      DEFAULT_DANMAKU_SETTINGS.opacity,
      0.2,
      1
    ),
    fontSize: clampNumber(
      record.fontSize,
      DEFAULT_DANMAKU_SETTINGS.fontSize,
      12,
      28
    ),
    speed: clampNumber(record.speed, DEFAULT_DANMAKU_SETTINGS.speed, 40, 240),
    area: area ?? DEFAULT_DANMAKU_SETTINGS.area,
    blockedKinds,
    mergeDuplicates:
      typeof record.mergeDuplicates === 'boolean'
        ? record.mergeDuplicates
        : DEFAULT_DANMAKU_SETTINGS.mergeDuplicates,
    blockedKeywordsText:
      typeof record.blockedKeywordsText === 'string'
        ? record.blockedKeywordsText
        : DEFAULT_DANMAKU_SETTINGS.blockedKeywordsText,
    blockedUsernamesText:
      typeof record.blockedUsernamesText === 'string'
        ? record.blockedUsernamesText
        : DEFAULT_DANMAKU_SETTINGS.blockedUsernamesText,
    hoverPause:
      typeof record.hoverPause === 'boolean'
        ? record.hoverPause
        : DEFAULT_DANMAKU_SETTINGS.hoverPause,
    showHeatBar:
      typeof record.showHeatBar === 'boolean'
        ? record.showHeatBar
        : DEFAULT_DANMAKU_SETTINGS.showHeatBar
  };
}

export interface DanmakuEntry {
  id: string;
  roomId: string;
  liveSessionId: string | null;
  username: string | null;
  content: string;
  receivedAtMs: number;
  kind: DanmakuKind;
  color?: string;
}

export interface DanmakuScheduleEntry extends DanmakuEntry {
  repeatCount: number;
}

export type DanmakuConnectionState = 'connecting' | 'open' | 'reconnecting' | 'closed';

const HEX_COLOR_PATTERN = /^#[0-9a-fA-F]{3,8}$/;

function parseMaybeString(value: unknown): string | undefined {
  return typeof value === 'string' && value.trim() ? value.trim() : undefined;
}

function parseMaybeTimestamp(value: unknown): number | undefined {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return value;
  }
  if (typeof value === 'string') {
    const timestamp = Date.parse(value);
    return Number.isNaN(timestamp) ? undefined : timestamp;
  }
  return undefined;
}

function resolveDanmakuKind(record: Record<string, unknown>, color: string | undefined): DanmakuKind {
  const rawKind =
    typeof record.kind === 'string'
      ? record.kind
      : typeof record.type === 'string'
        ? record.type
        : undefined;
  if (rawKind && isDanmakuKind(rawKind)) {
    return rawKind;
  }
  if (record.superchat === true || record.isSuperChat === true) {
    return 'superchat';
  }
  if (color) {
    return 'color';
  }
  return 'scroll';
}

/** Adapt a generated DTO or an untrusted WebSocket payload into a local danmaku entry. */
export function parseDanmakuMessage(
  payload: unknown,
  fallbackReceivedAtMs = Date.now()
): DanmakuEntry | undefined {
  if (!payload || typeof payload !== 'object') {
    return undefined;
  }
  const record = payload as Record<string, unknown>;
  const content = typeof record.content === 'string' ? record.content.trim() : '';
  if (!content) {
    return undefined;
  }
  const receivedAtMs = parseMaybeTimestamp(record.receivedAt) ?? fallbackReceivedAtMs;
  const id =
    parseMaybeString(record.id) ??
    `danmaku-${receivedAtMs}-${content.slice(0, 32)}-${Math.random().toString(36).slice(2, 8)}`;
  const colorCandidate = parseMaybeString(record.color);
  const color =
    colorCandidate && HEX_COLOR_PATTERN.test(colorCandidate) ? colorCandidate : undefined;
  const username = parseMaybeString(record.username) ?? null;
  return {
    id,
    roomId: parseMaybeString(record.roomId) ?? '',
    liveSessionId: parseMaybeString(record.liveSessionId) ?? null,
    username,
    content,
    receivedAtMs,
    kind: resolveDanmakuKind(record, color),
    ...(color ? { color } : {})
  };
}

export function danmakuFromResponse(message: DanmakuMessageResponse): DanmakuEntry | undefined {
  return parseDanmakuMessage(message);
}

export function splitDanmakuList(value: string): string[] {
  return value
    .split(/[\n,，;；]+/)
    .map((item) => item.trim().toLowerCase())
    .filter((item) => item.length > 0);
}

export function isDanmakuBlocked(
  entry: Pick<DanmakuEntry, 'content' | 'username' | 'kind'>,
  settings: Pick<DanmakuSettings, 'blockedKinds' | 'blockedKeywordsText' | 'blockedUsernamesText'>
): boolean {
  if (settings.blockedKinds.includes(entry.kind)) {
    return true;
  }
  const keywords = splitDanmakuList(settings.blockedKeywordsText);
  if (keywords.length > 0) {
    const content = entry.content.toLowerCase();
    if (keywords.some((keyword) => content.includes(keyword))) {
      return true;
    }
  }
  const usernames = splitDanmakuList(settings.blockedUsernamesText);
  if (usernames.length > 0 && entry.username) {
    const username = entry.username.toLowerCase();
    if (usernames.includes(username)) {
      return true;
    }
  }
  return false;
}

/** Filter blocked entries and merge duplicate content seen within the 10 second window. */
export function buildDanmakuSchedule(
  entries: DanmakuEntry[],
  settings: DanmakuSettings
): DanmakuScheduleEntry[] {
  const blockedKinds = new Set(settings.blockedKinds);
  const keywords = splitDanmakuList(settings.blockedKeywordsText);
  const usernames = new Set(splitDanmakuList(settings.blockedUsernamesText));
  const filtered = entries
    .filter((entry) => {
      if (blockedKinds.has(entry.kind)) {
        return false;
      }
      const content = entry.content.toLowerCase();
      if (keywords.some((keyword) => content.includes(keyword))) {
        return false;
      }
      if (entry.username && usernames.has(entry.username.toLowerCase())) {
        return false;
      }
      return true;
    })
    .sort((left, right) => left.receivedAtMs - right.receivedAtMs);

  if (!settings.mergeDuplicates) {
    return filtered.map((entry) => ({ ...entry, repeatCount: 1 }));
  }

  const schedule: DanmakuScheduleEntry[] = [];
  const clusters = new Map<string, { index: number; lastMs: number }>();
  for (const entry of filtered) {
    const cluster = clusters.get(entry.content);
    if (cluster && entry.receivedAtMs - cluster.lastMs <= DANMAKU_MERGE_WINDOW_MS) {
      schedule[cluster.index].repeatCount += 1;
      cluster.lastMs = entry.receivedAtMs;
      continue;
    }
    const index = schedule.length;
    schedule.push({ ...entry, repeatCount: 1 });
    clusters.set(entry.content, { index, lastMs: entry.receivedAtMs });
  }
  return schedule;
}

export function lowerBoundDanmakuSchedule(
  schedule: DanmakuScheduleEntry[],
  timeMs: number
): number {
  let low = 0;
  let high = schedule.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (schedule[middle].receivedAtMs < timeMs) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return low;
}

export interface DanmakuHeatBucket {
  startMs: number;
  endMs: number;
  count: number;
  intensity: number;
}

export interface DanmakuHeatModel {
  startMs: number;
  endMs: number;
  buckets: DanmakuHeatBucket[];
  maxCount: number;
  total: number;
}

export function buildDanmakuHeatModel(
  entries: Pick<DanmakuEntry, 'receivedAtMs'>[],
  startMs: number,
  endMs: number,
  bucketCount = 96
): DanmakuHeatModel | undefined {
  if (
    !Number.isFinite(startMs) ||
    !Number.isFinite(endMs) ||
    endMs <= startMs ||
    entries.length === 0
  ) {
    return undefined;
  }
  const span = endMs - startMs;
  const count = Math.min(160, Math.max(8, Math.round(bucketCount)));
  const bucketWidth = span / count;
  const buckets: DanmakuHeatBucket[] = Array.from({ length: count }, (_, index) => ({
    startMs: startMs + index * bucketWidth,
    endMs: startMs + (index + 1) * bucketWidth,
    count: 0,
    intensity: 0
  }));
  let total = 0;
  for (const entry of entries) {
    if (
      !Number.isFinite(entry.receivedAtMs) ||
      entry.receivedAtMs < startMs ||
      entry.receivedAtMs >= endMs
    ) {
      continue;
    }
    const index = Math.min(
      count - 1,
      Math.max(0, Math.floor((entry.receivedAtMs - startMs) / bucketWidth))
    );
    buckets[index].count += 1;
    total += 1;
  }
  if (total === 0) {
    return undefined;
  }
  const maxCount = buckets.reduce((highest, bucket) => Math.max(highest, bucket.count), 0);
  for (const bucket of buckets) {
    bucket.intensity = maxCount > 0 ? bucket.count / maxCount : 0;
  }
  return { startMs, endMs, buckets, maxCount, total };
}

export function truncateDanmakuContent(content: string, maxLength = DANMAKU_MAX_TEXT_LENGTH): string {
  const trimmed = content.trim();
  if (trimmed.length <= maxLength) {
    return trimmed;
  }
  return `${trimmed.slice(0, Math.max(1, maxLength - 1))}…`;
}

export function estimateDanmakuTextWidth(text: string, fontSize: number, repeatCount = 1): number {
  let width = 0;
  for (const char of text) {
    width += char.charCodeAt(0) > 0xff ? fontSize : fontSize * 0.58;
  }
  if (repeatCount > 1) {
    width += fontSize * (1.2 + 0.6 * String(repeatCount).length);
  }
  return Math.max(fontSize * 2, width);
}

export function danmakuAnimationDurationMs(
  distancePx: number,
  textWidthPx: number,
  speedPxPerSecond: number
): number {
  const speed = Math.min(240, Math.max(40, Number.isFinite(speedPxPerSecond) ? speedPxPerSecond : 110));
  const travel = Math.max(1, distancePx) + Math.max(1, textWidthPx);
  return Math.max(1_500, Math.round((travel / speed) * 1_000));
}
