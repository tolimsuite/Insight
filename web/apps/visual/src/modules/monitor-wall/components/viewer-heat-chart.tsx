import { AreaChartOutlined } from '@ant-design/icons';
import type {
  RecordingSegmentResponse,
  ViewerHeatBucketResponse,
  ViewerHeatResponse
} from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { Button, Empty, Flex, Spin, Typography, theme } from 'antd';
import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import type {
  FocusEvent,
  KeyboardEvent,
  MouseEvent,
  PointerEvent,
  ReactElement
} from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';
import {
  averageViewerCount,
  dayBounds,
  formatClockTimeMs,
  nearestPlayableSegment,
  niceViewerAxis,
  recordingSeekOffsetSeconds,
  selectViewerPeaks,
  viewerBucketAt
} from '../model';
import type { RecordingTimelineModel } from '../model';

const CHART_MARGIN = { top: 22, right: 12, bottom: 26, left: 42 };
const KEYBOARD_STEP_MS = 60_000;

interface ViewerHeatChartProps {
  roomId: string;
  dateKey: string;
  timeline: RecordingTimelineModel;
  segments: RecordingSegmentResponse[];
  previewMs?: number;
  onPreviewChange: (timestampMs: number | undefined) => void;
  onSelect: (segment: RecordingSegmentResponse, offsetSeconds?: number) => void;
  refreshToken?: number;
}

interface PlotSize {
  width: number;
  height: number;
}

interface ChartPoint {
  bucket: ViewerHeatBucketResponse;
  startedMs: number;
  endedMs: number;
  x: number;
  peakY: number;
  averageY: number;
}

function useElementSize<T extends HTMLElement>() {
  const [element, setElement] = useState<T | null>(null);
  const [size, setSize] = useState<PlotSize>({ width: 0, height: 0 });
  useEffect(() => {
    if (!element) {
      setSize({ width: 0, height: 0 });
      return;
    }
    const update = (): void => {
      const rect = element.getBoundingClientRect();
      const next = { width: Math.round(rect.width), height: Math.round(rect.height) };
      setSize((previous) =>
        previous.width === next.width && previous.height === next.height ? previous : next
      );
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, [element]);
  const ref = useCallback((node: T | null) => setElement(node), []);
  return { ref, size };
}

function bucketCenterMs(bucket: ViewerHeatBucketResponse): number {
  const startedAt = Date.parse(bucket.startedAt);
  const endedAt = Date.parse(bucket.endedAt);
  return (startedAt + endedAt) / 2;
}

function linePath(points: ChartPoint[], key: 'peakY' | 'averageY'): string {
  return points
    .map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x.toFixed(2)} ${point[key].toFixed(2)}`)
    .join(' ');
}

function splitSeries(points: ChartPoint[]): ChartPoint[][] {
  const groups: ChartPoint[][] = [];
  for (const point of points) {
    const group = groups[groups.length - 1];
    const previous = group?.[group.length - 1];
    if (group && previous && point.startedMs <= previous.endedMs + 1_000) {
      group.push(point);
    } else {
      groups.push([point]);
    }
  }
  return groups;
}

export function ViewerHeatChart({
  roomId,
  dateKey,
  timeline,
  segments,
  previewMs,
  onPreviewChange,
  onSelect,
  refreshToken = 0
}: ViewerHeatChartProps): ReactElement {
  const { token } = theme.useToken();
  const gradientId = `viewer-heat-${useId().replace(/:/g, '')}`;
  const { ref: plotRef, size } = useElementSize<HTMLDivElement>();
  const draggingRef = useRef(false);
  const suppressClickRef = useRef(false);
  const requestRef = useRef(0);
  const [response, setResponse] = useState<ViewerHeatResponse>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();
  const [retryToken, setRetryToken] = useState(0);
  const [hasKeyboardFocus, setHasKeyboardFocus] = useState(false);

  const bounds = useMemo(() => dayBounds(dateKey), [dateKey]);

  useEffect(() => {
    if (!bounds) {
      setResponse(undefined);
      return;
    }
    const request = ++requestRef.current;
    setLoading(true);
    setError(undefined);
    setResponse(undefined);
    apiClient.monitoring
      .getRoomViewerHeat({
        id: roomId,
        from: new Date(bounds.startMs).toISOString(),
        to: new Date(bounds.endMs).toISOString()
      })
      .then((result) => {
        if (request === requestRef.current) {
          setResponse(result.data);
        }
      })
      .catch((reason) => {
        if (request === requestRef.current) {
          setError(getApiErrorMessage(reason, '无法加载观看热度。'));
        }
      })
      .finally(() => {
        if (request === requestRef.current) {
          setLoading(false);
        }
      });
    return () => {
      requestRef.current += 1;
    };
  }, [bounds, dateKey, refreshToken, retryToken, roomId]);

  useErrorNotification({
    key: 'visual-recording-heat-error',
    title: '观看热度加载失败',
    error,
    onRetry: () => setRetryToken((value) => value + 1)
  });

  const visibleBuckets = useMemo(() => {
    const buckets = response?.buckets ?? [];
    return buckets
      .filter((bucket) => {
        const startedAt = Date.parse(bucket.startedAt);
        const endedAt = Date.parse(bucket.endedAt);
        return (
          Number.isFinite(startedAt) &&
          Number.isFinite(endedAt) &&
          endedAt > timeline.startMs &&
          startedAt < timeline.endMs
        );
      })
      .sort((left, right) => Date.parse(left.startedAt) - Date.parse(right.startedAt));
  }, [response, timeline.endMs, timeline.startMs]);

  const hostBands = useMemo(() => {
    const bands: Array<{ startMs: number; endMs: number }> = [];
    for (const interval of response?.hostIntervals ?? []) {
      const startedAt = Date.parse(interval.startedAt);
      const endedAt = interval.endedAt ? Date.parse(interval.endedAt) : timeline.endMs;
      if (!Number.isFinite(startedAt) || !Number.isFinite(endedAt)) {
        continue;
      }
      const clippedStart = Math.max(startedAt, timeline.startMs);
      const clippedEnd = Math.min(endedAt, timeline.endMs);
      if (clippedEnd > clippedStart) {
        bands.push({ startMs: clippedStart, endMs: clippedEnd });
      }
    }
    return bands;
  }, [response, timeline.endMs, timeline.startMs]);

  const peaks = useMemo(() => selectViewerPeaks(visibleBuckets), [visibleBuckets]);
  const overallAverage = useMemo(() => averageViewerCount(visibleBuckets), [visibleBuckets]);
  const maxViewers = visibleBuckets.reduce((highest, bucket) => Math.max(highest, bucket.maxViewers), 0);
  const axis = niceViewerAxis(maxViewers);
  const span = Math.max(1, timeline.endMs - timeline.startMs);
  const width = size.width;
  const height = size.height;
  const plotWidth = Math.max(1, width - CHART_MARGIN.left - CHART_MARGIN.right);
  const plotHeight = Math.max(1, height - CHART_MARGIN.top - CHART_MARGIN.bottom);
  const plotBottom = CHART_MARGIN.top + plotHeight;
  const xFor = (timestampMs: number): number =>
    CHART_MARGIN.left + ((timestampMs - timeline.startMs) / span) * plotWidth;
  const yFor = (viewers: number): number =>
    CHART_MARGIN.top + plotHeight * (1 - Math.min(1, Math.max(0, viewers / axis.max)));
  const clampTimestamp = (timestampMs: number): number =>
    Math.min(timeline.endMs, Math.max(timeline.startMs, timestampMs));

  const points: ChartPoint[] = visibleBuckets.map((bucket) => {
    const startedMs = Date.parse(bucket.startedAt);
    const endedMs = Date.parse(bucket.endedAt);
    const centerMs = clampTimestamp((startedMs + endedMs) / 2);
    return {
      bucket,
      startedMs,
      endedMs,
      x: xFor(centerMs),
      peakY: yFor(bucket.maxViewers),
      averageY: yFor(bucket.averageViewers)
    };
  });
  const series = splitSeries(points);

  const previewTime =
    previewMs !== undefined && Number.isFinite(previewMs) ? clampTimestamp(previewMs) : undefined;
  const previewX = previewTime === undefined ? undefined : xFor(previewTime);
  const previewBucket = previewTime === undefined ? undefined : viewerBucketAt(visibleBuckets, previewTime);
  const previewBucketCenter = previewBucket ? clampTimestamp(bucketCenterMs(previewBucket)) : undefined;

  const timestampFromClientX = (clientX: number, element: HTMLDivElement): number => {
    const rect = element.getBoundingClientRect();
    const ratio = rect.width > 0 ? (clientX - rect.left - CHART_MARGIN.left) / plotWidth : 0;
    return timeline.startMs + Math.min(1, Math.max(0, ratio)) * span;
  };

  const commitTimestamp = (timestampMs: number): void => {
    const clamped = clampTimestamp(timestampMs);
    const target = nearestPlayableSegment(segments, clamped);
    if (target) {
      onPreviewChange(clamped);
      onSelect(target, recordingSeekOffsetSeconds(target, clamped));
    }
  };

  const handlePointerDown = (event: PointerEvent<HTMLDivElement>): void => {
    if (event.button !== 0) {
      return;
    }
    suppressClickRef.current = false;
    draggingRef.current = true;
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // Pointer capture is an enhancement; dragging still works inside the chart.
    }
    event.currentTarget.focus({ preventScroll: true });
    onPreviewChange(timestampFromClientX(event.clientX, event.currentTarget));
  };

  const handlePointerMove = (event: PointerEvent<HTMLDivElement>): void => {
    onPreviewChange(timestampFromClientX(event.clientX, event.currentTarget));
  };

  const handlePointerUp = (event: PointerEvent<HTMLDivElement>): void => {
    if (!draggingRef.current) {
      return;
    }
    const timestamp = timestampFromClientX(event.clientX, event.currentTarget);
    draggingRef.current = false;
    try {
      event.currentTarget.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore a capture that the browser has already released.
    }
    suppressClickRef.current = true;
    window.setTimeout(() => {
      suppressClickRef.current = false;
    }, 0);
    commitTimestamp(timestamp);
  };

  const handlePointerCancel = (event: PointerEvent<HTMLDivElement>): void => {
    draggingRef.current = false;
    try {
      event.currentTarget.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore a capture that the browser has already released.
    }
  };

  const handleClick = (event: MouseEvent<HTMLDivElement>): void => {
    if (suppressClickRef.current) {
      suppressClickRef.current = false;
      return;
    }
    commitTimestamp(timestampFromClientX(event.clientX, event.currentTarget));
  };

  const handleFocus = (event: FocusEvent<HTMLDivElement>): void => {
    const keyboardFocus = event.currentTarget.matches(':focus-visible');
    setHasKeyboardFocus(keyboardFocus);
    if (keyboardFocus) {
      onPreviewChange(clampTimestamp(previewMs ?? timeline.startMs));
    }
  };

  const handleBlur = (): void => {
    setHasKeyboardFocus(false);
    onPreviewChange(undefined);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    const current = previewTime ?? timeline.startMs;
    let next: number | undefined;
    if (event.key === 'ArrowRight') {
      next = clampTimestamp(current + KEYBOARD_STEP_MS);
    } else if (event.key === 'ArrowLeft') {
      next = clampTimestamp(current - KEYBOARD_STEP_MS);
    } else if (event.key === 'Home') {
      next = timeline.startMs;
    } else if (event.key === 'End') {
      next = timeline.endMs;
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      commitTimestamp(current);
      return;
    } else if (event.key === 'Escape') {
      onPreviewChange(undefined);
      return;
    }
    if (next !== undefined) {
      event.preventDefault();
      onPreviewChange(next);
    }
  };

  const previewValueText =
    previewTime === undefined
      ? '未选择预览时间'
      : previewBucket
        ? `${formatClockTimeMs(previewTime)}，峰值 ${previewBucket.maxViewers} 人，均值 ${previewBucket.averageViewers.toFixed(1)} 人`
        : `${formatClockTimeMs(previewTime)}，该时段暂无观看快照`;

  const renderChart = (): ReactElement => {
    const tooltipWidth = 188;
    const tooltipHeight = previewBucket ? 58 : 40;
    const tooltipX =
      previewX === undefined
        ? 0
        : previewX + 12 + tooltipWidth > width - 4
          ? Math.max(4, previewX - 12 - tooltipWidth)
          : previewX + 12;
    const tooltipY = CHART_MARGIN.top + 6;
    return (
      <svg
        width={width}
        height={height}
        viewBox={`0 0 ${width} ${height}`}
        role="presentation"
        style={{ display: 'block', overflow: 'visible' }}
      >
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={token.colorPrimary} stopOpacity={0.24} />
            <stop offset="100%" stopColor={token.colorPrimary} stopOpacity={0.02} />
          </linearGradient>
        </defs>
        {hostBands.map((band, index) => (
          <rect
            key={`host-${index}`}
            x={xFor(band.startMs)}
            y={plotBottom - 5}
            width={Math.max(2, xFor(band.endMs) - xFor(band.startMs))}
            height={3}
            rx={1.5}
            fill={token.colorSuccess}
            fillOpacity={0.85}
          />
        ))}
        {previewBucket && previewBucketCenter !== undefined && (
          <rect
            x={xFor(clampTimestamp(Date.parse(previewBucket.startedAt)))}
            y={CHART_MARGIN.top}
            width={Math.max(
              2,
              xFor(clampTimestamp(Date.parse(previewBucket.endedAt))) -
                xFor(clampTimestamp(Date.parse(previewBucket.startedAt)))
            )}
            height={plotHeight}
            fill={token.colorPrimaryBg}
            opacity={0.65}
          />
        )}
        {axis.ticks.map((value) => {
          const y = yFor(value);
          return (
            <g key={value}>
              <line
                x1={CHART_MARGIN.left}
                x2={width - CHART_MARGIN.right}
                y1={y}
                y2={y}
                stroke={value === 0 ? token.colorBorder : token.colorBorderSecondary}
                strokeWidth={1}
                strokeDasharray={value === 0 ? undefined : '2 4'}
              />
              <text
                x={CHART_MARGIN.left - 8}
                y={y + 3.5}
                textAnchor="end"
                fontSize={11}
                fill={token.colorTextTertiary}
                style={{ fontVariantNumeric: 'tabular-nums' }}
              >
                {value}
              </text>
            </g>
          );
        })}
        {timeline.ticks.map((tick, index) => {
          const x = xFor(clampTimestamp(tick));
          return (
            <g key={tick}>
              <line
                x1={x}
                x2={x}
                y1={plotBottom}
                y2={plotBottom + 4}
                stroke={token.colorBorder}
              />
              <text
                x={x}
                y={plotBottom + 19}
                textAnchor={index === 0 ? 'start' : index === timeline.ticks.length - 1 ? 'end' : 'middle'}
                fontSize={11}
                fill={token.colorTextSecondary}
                style={{ fontVariantNumeric: 'tabular-nums' }}
              >
                {formatClockTimeMs(tick).slice(0, 5)}
              </text>
            </g>
          );
        })}
        {series.map((group, index) => {
          const peakLine = linePath(group, 'peakY');
          const area =
            group.length > 1
              ? `${peakLine} L ${group[group.length - 1].x.toFixed(2)} ${plotBottom} L ${group[0].x.toFixed(2)} ${plotBottom} Z`
              : '';
          return (
            <g key={`series-${index}`}>
              {area && <path d={area} fill={`url(#${gradientId})`} />}
              <path
                d={peakLine}
                fill="none"
                stroke={token.colorPrimary}
                strokeWidth={2}
                strokeLinecap="round"
                strokeLinejoin="round"
              />
              {group.length > 1 && (
                <path
                  d={linePath(group, 'averageY')}
                  fill="none"
                  stroke={token.colorPrimary}
                  strokeOpacity={0.55}
                  strokeWidth={1.5}
                  strokeDasharray="4 4"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              )}
              {group.length === 1 && (
                <circle
                  cx={group[0].x}
                  cy={group[0].peakY}
                  r={3}
                  fill={token.colorPrimary}
                />
              )}
            </g>
          );
        })}
        {peaks.map((peak, index) => {
          const center = clampTimestamp(bucketCenterMs(peak));
          const cx = xFor(center);
          const cy = yFor(peak.maxViewers);
          return (
            <g key={`peak-${peak.startedAt}`}>
              <title>{`第 ${index + 1} 峰值 ${formatClockTimeMs(center)}，${peak.maxViewers} 人`}</title>
              <line
                x1={cx}
                x2={cx}
                y1={Math.min(plotBottom, cy + 10)}
                y2={plotBottom}
                stroke={token.colorPrimary}
                strokeOpacity={0.26}
                strokeDasharray="2 4"
              />
              <circle
                cx={cx}
                cy={cy}
                r={10}
                fill={token.colorPrimary}
                stroke={token.colorBgContainer}
                strokeWidth={2}
              />
              <text
                x={cx}
                y={cy + 4}
                textAnchor="middle"
                fontSize={11}
                fontWeight={700}
                fill="var(--insight-on-accent)"
              >
                {index + 1}
              </text>
            </g>
          );
        })}
        {previewTime !== undefined && previewX !== undefined && (
          <>
            <line
              x1={previewX}
              x2={previewX}
              y1={CHART_MARGIN.top}
              y2={plotBottom}
              stroke={token.colorTextTertiary}
              strokeDasharray="3 4"
              pointerEvents="none"
            />
            {previewBucket && previewBucketCenter !== undefined && (
              <circle
                cx={xFor(previewBucketCenter)}
                cy={yFor(previewBucket.maxViewers)}
                r={4}
                fill={token.colorPrimary}
                stroke={token.colorBgContainer}
                strokeWidth={1.5}
                pointerEvents="none"
              />
            )}
            <g transform={`translate(${tooltipX} ${tooltipY})`} pointerEvents="none">
              <rect
                width={tooltipWidth}
                height={tooltipHeight}
                rx={token.borderRadiusLG}
                fill="var(--insight-tooltip-bg)"
                fillOpacity={0.96}
              />
              <text x={10} y={19} fontSize={12} fontWeight={600} fill="var(--insight-tooltip-text)">
                {formatClockTimeMs(previewTime)}
              </text>
              {previewBucket ? (
                <>
                  <text x={10} y={36} fontSize={11} fill="var(--insight-tooltip-text)">
                    {`峰值 ${previewBucket.maxViewers} 人 · 均值 ${previewBucket.averageViewers.toFixed(1)} 人`}
                  </text>
                  <text x={10} y={52} fontSize={10} fill="var(--insight-tooltip-text)" fillOpacity={0.7}>
                    {`${previewBucket.sampleCount} 次采样`}
                  </text>
                </>
              ) : (
                <text x={10} y={37} fontSize={11} fill="var(--insight-tooltip-text)" fillOpacity={0.8}>
                  该时段暂无观看快照
                </text>
              )}
            </g>
          </>
        )}
      </svg>
    );
  };

  return (
    <section
      aria-label="全天观看热度"
      style={{
        flex: '1 1 0',
        minWidth: 230,
        minHeight: 0,
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
        padding: '10px 12px 8px',
        borderRadius: token.borderRadiusLG,
        background: token.colorFillAlter,
        border: `1px solid ${token.colorBorderSecondary}`,
        boxSizing: 'border-box',
        overflow: 'hidden'
      }}
    >
      <Flex justify="space-between" align="center" gap={8} wrap>
        <Flex align="center" gap={7}>
          <AreaChartOutlined style={{ color: token.colorPrimary }} />
          <Typography.Text strong style={{ fontSize: 13 }}>
            全天观看热度
          </Typography.Text>
          <Typography.Text type="secondary" style={{ fontSize: 12 }}>
            每分钟观众数
          </Typography.Text>
        </Flex>
        {visibleBuckets.length > 0 && (
          <Flex align="center" gap={10} wrap>
              <Flex align="center" gap={10} wrap>
                <Flex align="center" gap={4}>
                  <span
                    aria-hidden
                    style={{ width: 14, height: 2, borderRadius: 1, background: token.colorPrimary }}
                  />
                  <Typography.Text type="secondary" style={{ fontSize: 11 }}>峰值</Typography.Text>
                </Flex>
                <Flex align="center" gap={4}>
                  <span
                    aria-hidden
                    style={{
                      width: 14,
                      height: 0,
                      borderTop: `2px dashed ${token.colorPrimary}`,
                      opacity: 0.55
                    }}
                  />
                  <Typography.Text type="secondary" style={{ fontSize: 11 }}>均值</Typography.Text>
                </Flex>
                {hostBands.length > 0 && (
                  <Flex align="center" gap={4}>
                    <span
                      aria-hidden
                      style={{
                        width: 12,
                        height: 3,
                        borderRadius: 1.5,
                        background: token.colorSuccess
                      }}
                    />
                    <Typography.Text type="secondary" style={{ fontSize: 11 }}>
                      主播在席
                    </Typography.Text>
                  </Flex>
                )}
              </Flex>
            <Typography.Text
              type="secondary"
              style={{ fontSize: 12, fontVariantNumeric: 'tabular-nums' }}
            >
              峰值 {maxViewers} 人
              {overallAverage !== undefined ? ` · 均值 ${overallAverage.toFixed(1)} 人` : ''}
            </Typography.Text>
          </Flex>
        )}
      </Flex>
      {loading && !response ? (
        <Flex align="center" justify="center" gap={10} style={{ flex: 1, minHeight: 120 }}>
          <Spin size="small" />
          <Typography.Text type="secondary" style={{ fontSize: 12 }}>
            正在加载观看热度…
          </Typography.Text>
        </Flex>
      ) : error && !response ? (
        <Flex align="center" justify="center" style={{ flex: 1, minHeight: 120 }}>
          <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="观看热度暂不可用" />
        </Flex>
      ) : !response || visibleBuckets.length === 0 ? (
        <Flex align="center" justify="center" style={{ flex: 1, minHeight: 120 }}>
          <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="当前录制时段暂无观看快照" />
        </Flex>
      ) : (
        <>
          <Flex align="center" gap={6} wrap>
              <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                观看峰值
              </Typography.Text>
              {peaks.map((peak, index) => {
                const center = clampTimestamp(bucketCenterMs(peak));
                const active = previewBucket?.startedAt === peak.startedAt;
                return (
                  <Button
                    key={peak.startedAt}
                    size="small"
                    onClick={() => commitTimestamp(center)}
                    aria-label={`定位到第 ${index + 1} 峰值 ${formatClockTimeMs(center)}，峰值 ${peak.maxViewers} 人`}
                    style={{
                      height: 24,
                      padding: '0 7px',
                      fontSize: 12,
                      fontVariantNumeric: 'tabular-nums',
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 5,
                      borderRadius: token.borderRadiusSM,
                      background: active ? token.colorPrimaryBg : token.colorBgContainer,
                      borderColor: active ? token.colorPrimaryBorder : token.colorBorderSecondary
                    }}
                  >
                    <span
                      aria-hidden
                      style={{
                        width: 15,
                        height: 15,
                        borderRadius: '50%',
                        display: 'inline-flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        fontSize: 10,
                        fontWeight: 700,
                        background: token.colorPrimary,
                        color: 'var(--insight-on-accent)'
                      }}
                    >
                      {index + 1}
                    </span>
                    <span>
                      {formatClockTimeMs(center).slice(0, 5)} · {peak.maxViewers} 人
                    </span>
                  </Button>
                );
              })}
          </Flex>
          <div
            ref={plotRef}
            role="slider"
            tabIndex={0}
            aria-label="观看热度图，左右方向键按分钟预览观众数，回车定位回放"
            aria-valuemin={timeline.startMs}
            aria-valuemax={timeline.endMs}
            aria-valuenow={previewTime ?? timeline.startMs}
            aria-valuetext={previewValueText}
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onPointerCancel={handlePointerCancel}
            onPointerLeave={() => {
              if (!draggingRef.current) {
                onPreviewChange(undefined);
              }
            }}
            onLostPointerCapture={() => {
              draggingRef.current = false;
            }}
            onClick={handleClick}
            onFocus={handleFocus}
            onBlur={handleBlur}
            onKeyDown={handleKeyDown}
            style={{
              flex: 1,
              minHeight: 120,
              position: 'relative',
              cursor: draggingRef.current ? 'grabbing' : 'crosshair',
              touchAction: 'none',
              userSelect: 'none',
              outline: hasKeyboardFocus ? `2px solid ${token.colorPrimaryBorder}` : 'none',
              outlineOffset: 2,
              borderRadius: token.borderRadiusSM
            }}
          >
            {width > 0 && height > 0 ? renderChart() : null}
          </div>
        </>
      )}
    </section>
  );
}
