import { PlayCircleOutlined, ReloadOutlined } from '@ant-design/icons';
import type { RecordingRunResponse, RecordingSegmentResponse } from '@insight/api-client';
import { formatDurationSeconds, getApiErrorMessage } from '@insight/site-utils';
import { Button, Card, Empty, Flex, Segmented, Select, Skeleton, Spin, Table, Typography, theme } from 'antd';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { ReactElement, ReactNode } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';
import { RecordingPlayer } from './recording-player';
import { RecordingTimeline } from './recording-timeline';
import { ViewerHeatChart } from './viewer-heat-chart';
import {
  buildDanmakuHeatModel,
  buildRecordingTimeline,
  danmakuFromResponse,
  dateKeyOf,
  formatBytes,
  formatClockTime,
  formatClockTimeMs,
  formatDateKeyLabel,
  nextPlayableSegmentId,
  recordingDates,
  recordingDurationSeconds,
  runOverlapsDay
} from '../model';
import type { DanmakuEntry } from '../model';

const RUN_PAGE_SIZE = 100;
const SEGMENT_PAGE_SIZE = 100;
const SEGMENT_FETCH_CONCURRENCY = 4;
const DANMAKU_PAGE_SIZE = 100;
const DANMAKU_MAX_PAGES = 25;
type RecordingReplayView = 'day' | 'slices';

function useSlicePageSize(): number {
  const [pageSize, setPageSize] = useState(() =>
    typeof window !== 'undefined' && window.innerHeight >= 950 ? 8 : 5
  );
  useEffect(() => {
    const update = (): void => setPageSize(window.innerHeight >= 950 ? 8 : 5);
    window.addEventListener('resize', update);
    update();
    return () => window.removeEventListener('resize', update);
  }, []);
  return pageSize;
}

async function fetchAllRecordingRuns(roomId: string): Promise<RecordingRunResponse[]> {
  const runs: RecordingRunResponse[] = [];
  let page = 1;
  for (;;) {
    const response = await apiClient.recordings.listRoomRecordingRuns({
      id: roomId,
      page,
      size: RUN_PAGE_SIZE
    });
    const items = response.data.items;
    runs.push(...items);
    if (items.length === 0 || runs.length >= response.data.total) {
      return runs;
    }
    page += 1;
  }
}

async function fetchRunSegments(roomId: string, runId: string): Promise<RecordingSegmentResponse[]> {
  const segments: RecordingSegmentResponse[] = [];
  let page = 1;
  for (;;) {
    const response = await apiClient.recordings.listRecordingRunSegments({
      id: roomId,
      runId,
      page,
      size: SEGMENT_PAGE_SIZE
    });
    const items = response.data.items;
    segments.push(...items);
    if (items.length === 0 || segments.length >= response.data.total) {
      return segments;
    }
    page += 1;
  }
}

async function fetchDaySegments(
  roomId: string,
  runs: RecordingRunResponse[],
  dateKey: string
): Promise<RecordingSegmentResponse[]> {
  const candidates = runs.filter((run) => runOverlapsDay(run, dateKey));
  const collected: RecordingSegmentResponse[] = [];
  let nextIndex = 0;
  const worker = async (): Promise<void> => {
    while (nextIndex < candidates.length) {
      const run = candidates[nextIndex];
      nextIndex += 1;
      const segments = await fetchRunSegments(roomId, run.id);
      for (const segment of segments) {
        if (segment.status === 'ready' && dateKeyOf(segment.startedAt) === dateKey) {
          collected.push(segment);
        }
      }
    }
  };
  await Promise.all(
    Array.from({ length: Math.min(SEGMENT_FETCH_CONCURRENCY, candidates.length) }, () => worker())
  );
  return collected.sort((left, right) => Date.parse(left.startedAt) - Date.parse(right.startedAt));
}

async function fetchSessionDanmaku(
  roomId: string,
  liveSessionId: string,
  rangeStartMs: number,
  rangeEndMs: number
): Promise<DanmakuEntry[]> {
  const collected = new Map<string, DanmakuEntry>();
  for (let page = 1; page <= DANMAKU_MAX_PAGES; page += 1) {
    const response = await apiClient.danmaku.listRoomDanmakuMessages({
      id: roomId,
      liveSessionId,
      page,
      size: DANMAKU_PAGE_SIZE
    });
    const items = response.data.items;
    if (items.length === 0) {
      break;
    }
    let reachedOlderMessages = false;
    for (const message of items) {
      const receivedAtMs = Date.parse(message.receivedAt);
      if (!Number.isNaN(receivedAtMs) && receivedAtMs < rangeStartMs) {
        reachedOlderMessages = true;
        continue;
      }
      if (!Number.isFinite(receivedAtMs) || receivedAtMs > rangeEndMs) {
        continue;
      }
      const entry = danmakuFromResponse(message);
      if (entry) {
        collected.set(entry.id, entry);
      }
    }
    if (
      reachedOlderMessages ||
      items.length < DANMAKU_PAGE_SIZE ||
      page * DANMAKU_PAGE_SIZE >= response.data.total
    ) {
      break;
    }
  }
  return [...collected.values()].sort((left, right) => left.receivedAtMs - right.receivedAtMs);
}

interface RecordingReplayProps {
  roomId: string;
  refreshToken?: number;
  fillHeight?: boolean;
}

export function RecordingReplay({ roomId, refreshToken = 0, fillHeight = false }: RecordingReplayProps): ReactElement {
  const { token } = theme.useToken();
  const slicePageSize = useSlicePageSize();

  const [localRefreshToken, setLocalRefreshToken] = useState(0);
  const [runs, setRuns] = useState<RecordingRunResponse[]>();
  const [runsError, setRunsError] = useState<string>();
  const [runsLoading, setRunsLoading] = useState(false);
  const [timelineDate, setTimelineDate] = useState<string>();
  const [segments, setSegments] = useState<RecordingSegmentResponse[]>();
  const [timelineError, setTimelineError] = useState<string>();
  const [timelineLoading, setTimelineLoading] = useState(false);
  const [timelineRetryToken, setTimelineRetryToken] = useState(0);
  const [viewMode, setViewMode] = useState<RecordingReplayView>('day');
  const [slicePage, setSlicePage] = useState(1);

  const [selectedSegmentId, setSelectedSegmentId] = useState<string>();
  const [autoPlay, setAutoPlay] = useState(false);
  const [playerAttempt, setPlayerAttempt] = useState(0);
  const [playbackComplete, setPlaybackComplete] = useState(false);
  const [playheadMs, setPlayheadMs] = useState<number>();
  const [startAtSeconds, setStartAtSeconds] = useState(0);
  const [sharedPreviewMs, setSharedPreviewMs] = useState<number>();
  const [danmakuMessages, setDanmakuMessages] = useState<DanmakuEntry[]>([]);
  const [danmakuError, setDanmakuError] = useState<string>();
  const [danmakuRetryToken, setDanmakuRetryToken] = useState(0);

  const runsRequestRef = useRef(0);
  const timelineRequestRef = useRef(0);
  const danmakuRequestRef = useRef(0);

  const loadRuns = useCallback(async (): Promise<void> => {
    const request = ++runsRequestRef.current;
    setRunsError(undefined);
    setRunsLoading(true);
    try {
      const items = await fetchAllRecordingRuns(roomId);
      if (request !== runsRequestRef.current) {
        return;
      }
      setRuns(items);
      const dates = recordingDates(items);
      setTimelineDate((previous) => (previous && dates.includes(previous) ? previous : dates[0]));
    } catch (reason) {
      if (request === runsRequestRef.current) {
        setRunsError(getApiErrorMessage(reason, '无法加载录制记录。'));
      }
    } finally {
      if (request === runsRequestRef.current) {
        setRunsLoading(false);
      }
    }
  }, [roomId]);

  useEffect(() => {
    runsRequestRef.current += 1;
    timelineRequestRef.current += 1;
    danmakuRequestRef.current += 1;
    setRuns(undefined);
    setRunsError(undefined);
    setRunsLoading(false);
    setTimelineDate(undefined);
    setSegments(undefined);
    setTimelineError(undefined);
    setTimelineLoading(false);
    setSelectedSegmentId(undefined);
    setAutoPlay(false);
    setPlayerAttempt(0);
    setPlaybackComplete(false);
    setPlayheadMs(undefined);
    setStartAtSeconds(0);
    setSharedPreviewMs(undefined);
    setSlicePage(1);
    setDanmakuMessages([]);
    setDanmakuError(undefined);
    setDanmakuRetryToken(0);
    void loadRuns();
    return () => {
      runsRequestRef.current += 1;
      timelineRequestRef.current += 1;
      danmakuRequestRef.current += 1;
    };
  }, [loadRuns, localRefreshToken, refreshToken]);

  useEffect(() => {
    if (!timelineDate || !runs) {
      return;
    }
    const request = ++timelineRequestRef.current;
    setTimelineLoading(true);
    setTimelineError(undefined);
    setSegments(undefined);
    setSelectedSegmentId(undefined);
    setAutoPlay(false);
    setPlaybackComplete(false);
    setPlayheadMs(undefined);
    setStartAtSeconds(0);
    setSharedPreviewMs(undefined);
    setSlicePage(1);
    fetchDaySegments(roomId, runs, timelineDate)
      .then((items) => {
        if (request !== timelineRequestRef.current) {
          return;
        }
        const first = items[0];
        setSegments(items);
        setSelectedSegmentId(first?.id);
        setAutoPlay(false);
        setPlaybackComplete(false);
        setPlayerAttempt((value) => value + 1);
        setPlayheadMs(first ? Date.parse(first.startedAt) : undefined);
        setStartAtSeconds(0);
      })
      .catch((reason) => {
        if (request === timelineRequestRef.current) {
          setTimelineError(getApiErrorMessage(reason, '无法加载录制时间线。'));
        }
      })
      .finally(() => {
        if (request === timelineRequestRef.current) {
          setTimelineLoading(false);
        }
      });
    return () => {
      timelineRequestRef.current += 1;
    };
  }, [roomId, runs, timelineDate, timelineRetryToken]);

  useErrorNotification({
    key: 'visual-recording-runs-error',
    title: '录制记录加载失败',
    error: runsError,
    onRetry: () => void loadRuns()
  });
  useErrorNotification({
    key: 'visual-recording-timeline-error',
    title: '录制时间线加载失败',
    error: timelineError,
    onRetry: () => setTimelineRetryToken((value) => value + 1)
  });
  useErrorNotification({
    key: 'visual-recording-danmaku-error',
    title: '弹幕记录加载失败',
    error: danmakuError,
    onRetry: () => setDanmakuRetryToken((value) => value + 1)
  });

  const timelineModel = useMemo(
    () => (segments ? buildRecordingTimeline(segments) : undefined),
    [segments]
  );
  const selectedSegment = segments?.find((segment) => segment.id === selectedSegmentId);
  const selectedIndex = selectedSegment && segments ? segments.indexOf(selectedSegment) : -1;
  const selectedRun =
    selectedSegment && runs ? runs.find((run) => run.id === selectedSegment.runId) : undefined;
  const selectedLiveSessionId = selectedRun?.liveSessionId;

  useEffect(() => {
    const request = ++danmakuRequestRef.current;
    setDanmakuError(undefined);
    setDanmakuMessages([]);
    if (!selectedLiveSessionId || !timelineModel) {
      return;
    }
    fetchSessionDanmaku(
      roomId,
      selectedLiveSessionId,
      timelineModel.startMs,
      timelineModel.endMs
    )
      .then((items) => {
        if (request === danmakuRequestRef.current) {
          setDanmakuMessages(items);
        }
      })
      .catch((reason: unknown) => {
        if (request === danmakuRequestRef.current) {
          setDanmakuError(getApiErrorMessage(reason, '无法加载弹幕记录。'));
        }
      });
    return () => {
      danmakuRequestRef.current += 1;
    };
  }, [
    danmakuRetryToken,
    roomId,
    selectedLiveSessionId,
    timelineModel?.endMs,
    timelineModel?.startMs
  ]);

  const danmakuHeat = useMemo(
    () =>
      timelineModel
        ? buildDanmakuHeatModel(danmakuMessages, timelineModel.startMs, timelineModel.endMs)
        : undefined,
    [danmakuMessages, timelineModel]
  );

  useEffect(() => {
    if (viewMode === 'slices' && selectedIndex >= 0) {
      setSlicePage(Math.floor(selectedIndex / slicePageSize) + 1);
    }
  }, [viewMode, selectedIndex, slicePageSize]);

  const todayKey = dateKeyOf(Date.now()) ?? '';
  const dateOptions = useMemo(
    () => (runs ? recordingDates(runs) : []).map((date) => ({
      value: date,
      label: formatDateKeyLabel(date, todayKey)
    })),
    [runs, todayKey]
  );

  const handleDateChange = (value: string): void => {
    if (value === timelineDate) {
      return;
    }
    setTimelineDate(value);
    setSegments(undefined);
    setTimelineError(undefined);
    setTimelineLoading(true);
    setSelectedSegmentId(undefined);
    setAutoPlay(false);
    setPlaybackComplete(false);
    setPlayheadMs(undefined);
    setStartAtSeconds(0);
    setSharedPreviewMs(undefined);
    setSlicePage(1);
  };

  const selectSegment = (segment: RecordingSegmentResponse, offsetSeconds = 0): void => {
    if (segment.status !== 'ready') {
      return;
    }
    const startedAt = Date.parse(segment.startedAt);
    const offset = Number.isFinite(offsetSeconds) ? Math.max(0, offsetSeconds) : 0;
    setSelectedSegmentId(segment.id);
    setStartAtSeconds(offset);
    setPlayheadMs(Number.isFinite(startedAt) ? startedAt + offset * 1000 : undefined);
    setAutoPlay(true);
    setPlayerAttempt((value) => value + 1);
    setPlaybackComplete(false);
  };

  const handleTimeUpdate = (seconds: number): void => {
    if (!selectedSegment) {
      return;
    }
    const startedAt = Date.parse(selectedSegment.startedAt);
    if (Number.isFinite(startedAt)) {
      setPlayheadMs(startedAt + Math.max(0, seconds) * 1000);
    }
  };

  const handleEnded = (): void => {
    const nextId = nextPlayableSegmentId(segments ?? [], selectedSegmentId);
    const following = segments?.find((segment) => segment.id === nextId);
    if (following) {
      setSelectedSegmentId(following.id);
      setPlayheadMs(Date.parse(following.startedAt));
      setStartAtSeconds(0);
      setAutoPlay(true);
      setPlayerAttempt((value) => value + 1);
      setPlaybackComplete(false);
      return;
    }
    setPlaybackComplete(true);
  };

  const retryPlayback = (): void => {
    setAutoPlay(true);
    setPlayerAttempt((value) => value + 1);
    setPlaybackComplete(false);
  };

  let content: ReactNode;
  if (runs === undefined) {
    content = runsError ? (
      <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="录制记录暂不可用" />
    ) : (
      <Skeleton active paragraph={{ rows: 4 }} />
    );
  } else if (runs.length === 0) {
    content = <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无录制记录" />;
  } else if (segments === undefined) {
    content = timelineError ? (
      <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="录制时间线暂不可用" />
    ) : (
      <Flex vertical align="center" justify="center" gap={12} style={{ padding: '48px 0' }}>
        <Spin />
        <Typography.Text type="secondary">正在加载录制时间线…</Typography.Text>
      </Flex>
    );
  } else if (!timelineModel || segments.length === 0) {
    content = <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="该日期暂无可回放的分段" />;
  } else {
    const legendSwatch = (background: string): ReactElement => (
      <span
        aria-hidden
        style={{ width: 14, height: 8, borderRadius: 2, background }}
      />
    );
    const slicePageCount = Math.max(1, Math.ceil(segments.length / slicePageSize));
    const currentSlicePage = Math.min(slicePage, slicePageCount);
    content = (
      <Flex
        vertical
        gap={8}
        style={fillHeight ? { flex: '1 1 auto', minHeight: 0 } : undefined}
      >
        {viewMode === 'day' && (
          <div
            style={{
              flex: '0 0 auto',
            padding: '8px 12px 4px',
            borderRadius: token.borderRadiusLG,
            background: token.colorFillAlter,
            border: `1px solid ${token.colorBorderSecondary}`
          }}
        >
          <Flex justify="space-between" align="center" gap={12} wrap style={{ marginBottom: 2 }}>
            <Flex align="center" gap={14} wrap>
              <Flex align="center" gap={5}>
                {legendSwatch(token.colorPrimary)}
                <Typography.Text type="secondary" style={{ fontSize: 12 }}>已录制</Typography.Text>
              </Flex>
              <Flex align="center" gap={5}>
                {legendSwatch(
                  `repeating-linear-gradient(135deg, ${token.colorFillSecondary} 0 3px, ${token.colorFillTertiary} 3px 6px)`
                )}
                <Typography.Text type="secondary" style={{ fontSize: 12 }}>未录制</Typography.Text>
              </Flex>
            </Flex>
            <Typography.Text
              type="secondary"
              style={{ fontSize: 12, fontVariantNumeric: 'tabular-nums' }}
            >
              {playbackComplete
                ? '已播放完最后一段'
                : selectedSegment
                  ? `第 ${selectedIndex + 1} 段 / 共 ${segments.length} 段 · ${formatClockTime(selectedSegment.startedAt)}–${formatClockTime(selectedSegment.endedAt)}`
                  : '点击时间线选择回放位置'}
              {' · 最新录制至 '}
              {formatClockTimeMs(timelineModel.endMs)}
            </Typography.Text>
          </Flex>
          <RecordingTimeline
            timeline={timelineModel}
            segments={segments}
            selectedSegmentId={selectedSegmentId}
            playheadMs={playheadMs}
            sharedPreviewMs={sharedPreviewMs}
            danmakuHeat={danmakuHeat}
            onPreviewChange={setSharedPreviewMs}
            onSelect={selectSegment}
          />
          </div>
        )}
        <div
          style={{
            display: 'flex',
            gap: 16,
            minHeight: 0,
            flex: fillHeight ? '1 1 auto' : undefined
          }}
        >
          <div
            style={{
              position: 'relative',
              aspectRatio: '9 / 16',
              overflow: 'hidden',
              borderRadius: token.borderRadiusLG,
              background: token.colorFillQuaternary,
              ...(fillHeight
                ? { height: '100%', flex: '0 0 auto' }
                : { width: 'min(100%, 320px)' })
            }}
          >
            {selectedSegment ? (
              <RecordingPlayer
                key={`${selectedSegment.id}:${playerAttempt}`}
                url={selectedSegment.contentUrl}
                label={`${formatClockTime(selectedSegment.startedAt)} 开始的录制回放`}
                autoPlay={autoPlay}
                startAtSeconds={startAtSeconds}
                danmakuMessages={selectedLiveSessionId ? danmakuMessages : undefined}
                segmentStartedAt={selectedSegment.startedAt}
                onEnded={handleEnded}
                onRetry={retryPlayback}
                onTimeUpdate={handleTimeUpdate}
              />
            ) : (
              <Flex vertical align="center" justify="center" style={{ height: '100%' }}>
                <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="点击时间线选择回放位置" />
              </Flex>
            )}
          </div>
          {viewMode === 'day' ? (
            <ViewerHeatChart
              roomId={roomId}
              dateKey={timelineDate ?? ''}
              timeline={timelineModel}
              segments={segments}
              previewMs={sharedPreviewMs}
              onPreviewChange={setSharedPreviewMs}
              onSelect={selectSegment}
              refreshToken={refreshToken + localRefreshToken + timelineRetryToken}
            />
          ) : (
            <Flex vertical gap={10} style={{ flex: 1, minWidth: 0, minHeight: 0 }}>
              <Flex justify="space-between" align="center" gap={8} wrap>
                <Flex align="center" gap={8}>
                  <Typography.Text strong style={{ fontSize: 13 }}>分片列表</Typography.Text>
                  <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                    共 {segments.length} 段
                  </Typography.Text>
                </Flex>
                <Typography.Text
                  type="secondary"
                  style={{ fontSize: 12, fontVariantNumeric: 'tabular-nums' }}
                >
                  {selectedSegment
                    ? '当前第 ' + (selectedIndex + 1) + ' 段 · ' + formatClockTime(selectedSegment.startedAt) + '–' + formatClockTime(selectedSegment.endedAt)
                    : '点击任一分片开始回放'}
                </Typography.Text>
              </Flex>
              <Table<RecordingSegmentResponse>
                size="small"
                rowKey="id"
                dataSource={segments}
                pagination={{
                  current: currentSlicePage,
                  pageSize: slicePageSize,
                  total: segments.length,
                  size: 'small',
                  showSizeChanger: false,
                  showTotal: (total) => '共 ' + total + ' 段',
                  onChange: (page) => setSlicePage(page)
                }}
                onRow={(record) => {
                  const active = record.id === selectedSegmentId;
                  return {
                    tabIndex: 0,
                    'aria-current': active ? 'true' : undefined,
                    onClick: () => selectSegment(record, 0),
                    onKeyDown: (event) => {
                      if (event.key === 'Enter' || event.key === ' ') {
                        event.preventDefault();
                        selectSegment(record, 0);
                      }
                    },
                    style: {
                      cursor: 'pointer',
                      background: active ? token.colorPrimaryBg : undefined
                    }
                  };
                }}
                columns={[
                  {
                    title: '#',
                    key: 'ordinal',
                    width: 48,
                    align: 'center',
                    render: (_value, record) =>
                      segments.findIndex((segment) => segment.id === record.id) + 1
                  },
                  {
                    title: '起止时间',
                    key: 'time',
                    render: (_value, record) => (
                      <span style={{ fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}>
                        {formatClockTime(record.startedAt)}–{formatClockTime(record.endedAt)}
                      </span>
                    )
                  },
                  {
                    title: '时长',
                    key: 'duration',
                    width: 82,
                    render: (_value, record) => (
                      <span style={{ whiteSpace: 'nowrap' }}>
                        {formatDurationSeconds(recordingDurationSeconds(record) ?? 0)}
                      </span>
                    )
                  },
                  {
                    title: '大小',
                    key: 'size',
                    width: 78,
                    render: (_value, record) => formatBytes(record.byteSize)
                  },
                  {
                    title: '操作',
                    key: 'action',
                    width: 64,
                    render: (_value, record) => (
                      <Button
                        type="link"
                        size="small"
                        style={{ padding: 0 }}
                        onClick={(event) => {
                          event.stopPropagation();
                          selectSegment(record, 0);
                        }}
                      >
                        {record.id === selectedSegmentId ? '播放中' : '播放'}
                      </Button>
                    )
                  }
                ]}
              />
            </Flex>
          )}
        </div>
      </Flex>
    );
  }

  return (
    <Card
      size="small"
      title={
        <Flex align="center" gap={12}>
          <Flex align="center" gap={8}>
            <PlayCircleOutlined style={{ color: token.colorPrimary }} />
            <span>回放与历史录制</span>
          </Flex>
          <Segmented
            size="small"
            value={viewMode}
            options={[
              { label: '全天', value: 'day' },
              { label: '分片', value: 'slices' }
            ]}
            onChange={(value) => {
              const nextView = value as RecordingReplayView;
              setViewMode(nextView);
              if (nextView === 'slices') {
                setSharedPreviewMs(undefined);
              }
            }}
            aria-label="回放视图"
          />
        </Flex>
      }
      extra={
        <Flex align="center" gap={4}>
          <Typography.Text type="secondary" style={{ fontSize: 12 }}>日期</Typography.Text>
          <Select
            size="small"
            value={timelineDate}
            placeholder="选择日期"
            options={dateOptions}
            loading={runsLoading}
            disabled={dateOptions.length === 0}
            onChange={handleDateChange}
            popupMatchSelectWidth={false}
            aria-label="选择录制日期"
            style={{ width: 136 }}
          />
          <Button
            type="text"
            size="small"
            icon={<ReloadOutlined />}
            aria-label="刷新回放与历史录制"
            loading={runsLoading || timelineLoading}
            onClick={() => setLocalRefreshToken((value) => value + 1)}
          />
        </Flex>
      }
      style={{
        width: '100%',
        ...(fillHeight
          ? { flex: '1 1 auto', minHeight: 0, display: 'flex', flexDirection: 'column' }
          : {})
      }}
      styles={{
        body: {
          padding: '10px 20px 12px',
          ...(fillHeight
            ? { flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }
            : {})
        }
      }}
    >
      {content}
    </Card>
  );
}
