import type {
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
