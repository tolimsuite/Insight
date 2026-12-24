import { describe, expect, it } from 'bun:test';
import type {
  RecordingRunResponse,
  RecordingSegmentResponse,
  ViewerHeatBucketResponse
} from '@insight/api-client';

import {
  buildRecordingTimeline,
  averageViewerCount,
  dateKeyOf,
  dayBounds,
  formatBytes,
  formatClockTime,
  formatClockTimeMs,
  formatDateKeyLabel,
  formatShortDateTime,
  mergePlayableRanges,
  nearestPlayableSegment,
  niceViewerAxis,
  nextPlayableSegmentId,
  recordingDates,
  recordingDurationSeconds,
  recordingSeekOffsetSeconds,
  runOverlapsDay,
  selectViewerPeaks,
  timelineTicks,
  viewerBucketAt
} from '../src/modules/monitor-wall/model';

function localIso(month: number, day: number, hour: number, minute: number, second = 0): string {
  return new Date(2026, month - 1, day, hour, minute, second).toISOString();
}

function segment(
  id: string,
  status: string,
  sequence: number,
  startedAt = localIso(12, 24, 8, 52, 47),
  endedAt = localIso(12, 24, 8, 53, 45)
): RecordingSegmentResponse {
  return {
    id,
    runId: 'run-1',
    sequence,
    status,
    attempts: 0,
    deletionAttempts: 0,
    contentType: 'video/mp2t',
    contentUrl: `/content/${id}`,
    startedAt,
    endedAt
  };
}

function run(id: string, startedAt: string, endedAt: string | null): RecordingRunResponse {
  return {
    id,
    roomId: 'room-1',
    liveSessionId: 'session-1',
    status: 'completed',
    startedAt,
    endedAt
  };
}

describe('recording replay helpers', () => {
  it('finds the next ready segment after the one being played', () => {
    const segments = [
      segment('a', 'ready', 0),
      segment('b', 'failed', 1),
      segment('c', 'ready', 2),
      segment('d', 'deleting', 3)
    ];
    expect(nextPlayableSegmentId(segments, 'a')).toBe('c');
    expect(nextPlayableSegmentId(segments, 'c')).toBeUndefined();
    expect(nextPlayableSegmentId(segments, undefined)).toBe('a');
  });

  it('computes a recording duration from its start and end timestamps', () => {
    expect(
      recordingDurationSeconds({
        startedAt: '2026-12-23T10:00:00Z',
        endedAt: '2026-12-23T11:02:05Z'
      })
    ).toBe(3725);
    expect(
      recordingDurationSeconds({ startedAt: '2026-12-23T10:00:00Z', endedAt: null }, Date.parse('2026-12-23T10:10:00Z'))
    ).toBe(600);
    expect(
      recordingDurationSeconds({ startedAt: '2026-12-23T11:00:00Z', endedAt: '2026-12-23T10:00:00Z' })
    ).toBeUndefined();
    expect(recordingDurationSeconds({ startedAt: 'not-a-date', endedAt: null })).toBeUndefined();
  });

  it('formats local clock and compact date-time labels', () => {
    const localMorning = new Date(2026, 11, 24, 8, 52, 47).toISOString();
    expect(formatClockTime(localMorning)).toBe('08:52:47');
    expect(formatClockTimeMs(Date.parse(localMorning))).toBe('08:52:47');
    expect(formatShortDateTime(localMorning)).toBe('12/24 08:52');
    expect(formatClockTime('not-a-date')).toBe('—');
    expect(formatShortDateTime(undefined)).toBe('—');
  });

  it('maps local timestamps to day keys and day boundaries', () => {
    expect(dateKeyOf(localIso(12, 24, 8, 52, 47))).toBe('2026-12-24');
    expect(dateKeyOf(Date.parse(localIso(12, 24, 8, 52, 47)))).toBe('2026-12-24');
    expect(dateKeyOf('not-a-date')).toBeUndefined();
    expect(dayBounds('2026-12-24')).toEqual({
      startMs: new Date(2026, 11, 24).getTime(),
      endMs: new Date(2026, 11, 25).getTime()
    });
    expect(dayBounds('2026-02-30')).toBeUndefined();
    expect(dayBounds('not-a-day')).toBeUndefined();
    expect(formatDateKeyLabel('2026-12-24', '2026-12-24')).toBe('今天 · 12-24');
    expect(formatDateKeyLabel('2026-12-23', '2026-12-24')).toBe('12-23');
    expect(formatDateKeyLabel('2025-12-24', '2026-12-24')).toBe('2025-12-24');
  });

  it('derives available dates and identifies runs that touch a day', () => {
    const runs = [
      run('long', localIso(12, 23, 17, 51), localIso(12, 24, 8, 49)),
      run('next', localIso(12, 24, 9, 40), null)
    ];
    expect(recordingDates(runs)).toEqual(['2026-12-24', '2026-12-23']);
    expect(runOverlapsDay(runs[0], '2026-12-23')).toBe(true);
    expect(runOverlapsDay(runs[0], '2026-12-24')).toBe(true);
    expect(runOverlapsDay(runs[0], '2026-12-25')).toBe(false);
    expect(runOverlapsDay(runs[1], '2026-12-23')).toBe(false);
    expect(runOverlapsDay(runs[1], '2026-12-24')).toBe(true);
  });

  it('merges adjacent ready segments and leaves real gaps open', () => {
    const ranges = mergePlayableRanges([
      segment('a', 'ready', 0, localIso(12, 24, 10, 0), localIso(12, 24, 10, 1)),
      segment('b', 'ready', 1, localIso(12, 24, 10, 1, 1), localIso(12, 24, 10, 2)),
      segment('c', 'failed', 2, localIso(12, 24, 10, 2), localIso(12, 24, 10, 3)),
      segment('d', 'ready', 3, localIso(12, 24, 10, 2, 10), localIso(12, 24, 10, 3)),
      segment('e', 'ready', 4, localIso(12, 24, 10, 3, 1), localIso(12, 24, 10, 4))
    ]);
    expect(ranges).toEqual([
      {
        startMs: new Date(2026, 11, 24, 10, 0).getTime(),
        endMs: new Date(2026, 11, 24, 10, 2).getTime()
      },
      {
        startMs: new Date(2026, 11, 24, 10, 2, 10).getTime(),
        endMs: new Date(2026, 11, 24, 10, 4).getTime()
      }
    ]);
  });

  it('builds timeline bounds, ranges, ticks, and nearest segment lookup', () => {
    const first = segment('a', 'ready', 0, localIso(12, 24, 10, 0), localIso(12, 24, 10, 1));
    const second = segment('b', 'ready', 1, localIso(12, 24, 10, 5), localIso(12, 24, 10, 6));
    expect(buildRecordingTimeline([])).toBeUndefined();
    expect(buildRecordingTimeline([segment('f', 'failed', 0)])).toBeUndefined();
    const timeline = buildRecordingTimeline([second, first]);
    expect(timeline?.startMs).toBe(new Date(2026, 11, 24, 10, 0).getTime());
    expect(timeline?.endMs).toBe(new Date(2026, 11, 24, 10, 6).getTime());
    expect(timeline?.ranges).toHaveLength(2);
    expect(timeline?.ticks[0]).toBe(timeline?.startMs);
    expect(timeline?.ticks[4]).toBe(timeline?.endMs);
    expect(timelineTicks(5, 5)).toEqual([5]);
    const inside = new Date(2026, 11, 24, 10, 0, 30).getTime();
    expect(nearestPlayableSegment([first, second], inside)?.id).toBe('a');
    expect(nearestPlayableSegment([first, second], new Date(2026, 11, 24, 10, 4, 30).getTime())?.id).toBe('b');
    expect(nearestPlayableSegment([first, second], new Date(2026, 11, 24, 10, 5, 30).getTime())?.id).toBe('b');
    expect(nearestPlayableSegment([segment('f', 'failed', 0)], inside)).toBeUndefined();
  });

  it('formats byte sizes for the timeline summary', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(2048)).toBe('2.00 KB');
    expect(formatBytes(1024 ** 3)).toBe('1.00 GB');
    expect(formatBytes(1_758_640_172)).toBe('1.64 GB');
    expect(formatBytes(undefined)).toBe('—');
  });

  it('computes an in-segment playback offset for a dragged timestamp', () => {
    const first = segment('a', 'ready', 0, localIso(12, 24, 10, 0), localIso(12, 24, 10, 1));
    const start = Date.parse(localIso(12, 24, 10, 0));
    expect(recordingSeekOffsetSeconds(first, start)).toBe(0);
    expect(recordingSeekOffsetSeconds(first, start + 30_500)).toBe(30.5);
    expect(recordingSeekOffsetSeconds(first, start + 60_000)).toBeCloseTo(59.95);
    expect(recordingSeekOffsetSeconds(first, start - 5_000)).toBe(0);
    expect(recordingSeekOffsetSeconds(first, start + 70_000)).toBe(0);
    expect(recordingSeekOffsetSeconds(segment('b', 'failed', 1), start + 30_000)).toBe(0);
  });

  it('builds a rounded viewer axis with integer ticks', () => {
    expect(niceViewerAxis(14)).toEqual({ max: 15, ticks: [0, 5, 10, 15] });
    expect(niceViewerAxis(1)).toEqual({ max: 1, ticks: [0, 1] });
    expect(niceViewerAxis(6)).toEqual({ max: 6, ticks: [0, 2, 4, 6] });
    expect(niceViewerAxis(42)).toEqual({ max: 60, ticks: [0, 20, 40, 60] });
    expect(niceViewerAxis(0)).toEqual({ max: 1, ticks: [0, 1] });
  });

  it('selects separated top viewer peaks and falls back to the next highest', () => {
    const bucket = (minute: number, maxViewers: number): ViewerHeatBucketResponse => {
      const startedAt = new Date(2026, 11, 24, 9, minute).getTime();
      return {
        startedAt: new Date(startedAt).toISOString(),
        endedAt: new Date(startedAt + 60_000).toISOString(),
        maxViewers,
        averageViewers: maxViewers - 1,
        sampleCount: 6
      };
    };
    const peaks = selectViewerPeaks([
      bucket(29, 14),
      bucket(30, 13),
      bucket(3, 12),
      bucket(25, 12),
      bucket(10, 12)
    ]);
    expect(peaks.map((peak) => peak.maxViewers)).toEqual([14, 12, 12]);
    expect(peaks.map((peak) => peak.startedAt)).toEqual([
      bucket(29, 14).startedAt,
      bucket(3, 12).startedAt,
      bucket(10, 12).startedAt
    ]);
    expect(selectViewerPeaks([bucket(29, 14), bucket(30, 13)], 3, 0)).toHaveLength(2);
  });

  it('looks up the minute bucket at a timestamp and weights the average by samples', () => {
    const startedAt = new Date(2026, 11, 24, 9, 29).getTime();
    const first: ViewerHeatBucketResponse = {
      startedAt: new Date(startedAt).toISOString(),
      endedAt: new Date(startedAt + 60_000).toISOString(),
      maxViewers: 14,
      averageViewers: 10,
      sampleCount: 4
    };
    const second: ViewerHeatBucketResponse = {
      startedAt: new Date(startedAt + 60_000).toISOString(),
      endedAt: new Date(startedAt + 120_000).toISOString(),
      maxViewers: 12,
      averageViewers: 8,
      sampleCount: 2
    };
    expect(viewerBucketAt([first, second], startedAt + 59_999)).toBe(first);
    expect(viewerBucketAt([first, second], startedAt + 60_000)).toBe(second);
    expect(viewerBucketAt([first, second], startedAt - 1)).toBeUndefined();
    expect(viewerBucketAt([first, second], startedAt + 120_000)).toBeUndefined();
    expect(averageViewerCount([first, second])).toBeCloseTo(28 / 3);
    expect(averageViewerCount([])).toBeUndefined();
  });
});
