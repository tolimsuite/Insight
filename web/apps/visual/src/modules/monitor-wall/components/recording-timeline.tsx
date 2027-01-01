import type { RecordingSegmentResponse } from '@insight/api-client';
import { theme } from 'antd';
import { useRef, useState } from 'react';
import type { FocusEvent, KeyboardEvent, MouseEvent, PointerEvent, ReactElement } from 'react';

import {
  formatClockTimeMs,
  nearestPlayableSegment,
  recordingSeekOffsetSeconds
} from '../model';
import type { DanmakuHeatModel, RecordingTimelineModel } from '../model';
import { DanmakuHeatBar } from './danmaku-heat-bar';

interface RecordingTimelineProps {
  timeline: RecordingTimelineModel;
  segments: RecordingSegmentResponse[];
  selectedSegmentId?: string;
  playheadMs?: number;
  sharedPreviewMs?: number;
  danmakuHeat?: DanmakuHeatModel;
  onPreviewChange?: (timestampMs: number | undefined) => void;
  onSelect: (segment: RecordingSegmentResponse, offsetSeconds?: number) => void;
}

function labelTransform(index: number, count: number): string {
  if (index === 0) {
    return 'translateX(0)';
  }
  if (index === count - 1) {
    return 'translateX(-100%)';
  }
  return 'translateX(-50%)';
}

export function RecordingTimeline({
  timeline,
  segments,
  selectedSegmentId,
  playheadMs,
  sharedPreviewMs,
  danmakuHeat,
  onPreviewChange,
  onSelect
}: RecordingTimelineProps): ReactElement {
  const { token } = theme.useToken();
  const [hoverMs, setHoverMs] = useState<number>();
  const [dragMs, setDragMs] = useState<number>();
  const [hasFocus, setHasFocus] = useState(false);
  const draggingRef = useRef(false);
  const suppressClickRef = useRef(false);

  const span = Math.max(1, timeline.endMs - timeline.startMs);
  const percentOf = (timestamp: number): number =>
    Math.min(100, Math.max(0, ((timestamp - timeline.startMs) / span) * 100));
  const timestampAt = (ratio: number): number =>
    timeline.startMs + Math.min(1, Math.max(0, ratio)) * span;

  const selectedSegment = segments.find((segment) => segment.id === selectedSegmentId);
  const selectedStart = selectedSegment ? Date.parse(selectedSegment.startedAt) : Number.NaN;
  const selectedEnd = selectedSegment ? Date.parse(selectedSegment.endedAt) : Number.NaN;
  const playhead =
    playheadMs !== undefined && Number.isFinite(playheadMs)
      ? Math.min(Math.max(playheadMs, timeline.startMs), timeline.endMs)
      : undefined;
  const previewMs =
    dragMs ?? hoverMs ?? sharedPreviewMs ?? (hasFocus ? (playhead ?? timeline.startMs) : undefined);
  const previewCovered =
    previewMs !== undefined &&
    timeline.ranges.some((range) => previewMs >= range.startMs && previewMs <= range.endMs);

  const timestampFromPoint = (clientX: number, element: HTMLDivElement): number => {
    const rect = element.getBoundingClientRect();
    return timestampAt(rect.width > 0 ? (clientX - rect.left) / rect.width : 0);
  };

  const commitPoint = (timestamp: number): void => {
    const target = nearestPlayableSegment(segments, timestamp);
    if (target) {
      onSelect(target, recordingSeekOffsetSeconds(target, timestamp));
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
      // Pointer capture is an enhancement; dragging still works inside the track.
    }
    event.currentTarget.focus({ preventScroll: true });
    const timestamp = timestampFromPoint(event.clientX, event.currentTarget);
    setDragMs(timestamp);
    setHoverMs(timestamp);
    onPreviewChange?.(timestamp);
  };

  const handlePointerMove = (event: PointerEvent<HTMLDivElement>): void => {
    const timestamp = timestampFromPoint(event.clientX, event.currentTarget);
    if (draggingRef.current) {
      setDragMs(timestamp);
    } else {
      setHoverMs(timestamp);
    }
    onPreviewChange?.(timestamp);
  };

  const handlePointerUp = (event: PointerEvent<HTMLDivElement>): void => {
    if (!draggingRef.current) {
      return;
    }
    const timestamp = timestampFromPoint(event.clientX, event.currentTarget);
    draggingRef.current = false;
    setDragMs(undefined);
    setHoverMs(timestamp);
    onPreviewChange?.(timestamp);
    try {
      event.currentTarget.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore a capture that the browser has already released.
    }
    suppressClickRef.current = true;
    window.setTimeout(() => {
      suppressClickRef.current = false;
    }, 0);
    commitPoint(timestamp);
  };

  const handlePointerCancel = (event: PointerEvent<HTMLDivElement>): void => {
    draggingRef.current = false;
    setDragMs(undefined);
    onPreviewChange?.(undefined);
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
    commitPoint(timestampFromPoint(event.clientX, event.currentTarget));
  };

  const handleFocus = (event: FocusEvent<HTMLDivElement>): void => {
    const keyboardFocus = event.currentTarget.matches(':focus-visible');
    setHasFocus(keyboardFocus);
    if (keyboardFocus) {
      onPreviewChange?.(playhead ?? timeline.startMs);
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    if (segments.length === 0) {
      return;
    }
    const index = segments.findIndex((segment) => segment.id === selectedSegmentId);
    let target: RecordingSegmentResponse | undefined;
    if (event.key === 'ArrowRight') {
      target = segments[index < 0 ? 0 : (index + 1) % segments.length];
    } else if (event.key === 'ArrowLeft') {
      target = segments[index < 0 ? segments.length - 1 : (index - 1 + segments.length) % segments.length];
    } else if (event.key === 'Home') {
      target = segments[0];
    } else if (event.key === 'End') {
      target = segments[segments.length - 1];
    } else if (event.key === ' ' || event.key === 'Enter') {
      target = selectedSegment ?? segments[0];
    }
    if (!target) {
      return;
    }
    event.preventDefault();
    onSelect(target);
  };

  const previewPercent = previewMs === undefined ? undefined : percentOf(previewMs);
  const playheadPercent = playhead === undefined ? undefined : percentOf(playhead);

  return (
    <div style={{ padding: '0 8px' }}>
      <DanmakuHeatBar heat={danmakuHeat} />
      <div
        role="slider"
        tabIndex={0}
        aria-label="录制时间线，拖动可预览并定位，左右方向键切换可回放分段"
        aria-valuemin={timeline.startMs}
        aria-valuemax={timeline.endMs}
        aria-valuenow={playhead ?? timeline.startMs}
        aria-valuetext={`${formatClockTimeMs(playhead ?? timeline.startMs)}，共 ${segments.length} 段可回放`}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerCancel}
        onPointerLeave={() => {
          if (!draggingRef.current) {
            setHoverMs(undefined);
            onPreviewChange?.(undefined);
          }
        }}
        onLostPointerCapture={() => {
          if (draggingRef.current) {
            draggingRef.current = false;
            setDragMs(undefined);
            onPreviewChange?.(undefined);
          }
        }}
        onClick={handleClick}
        onKeyDown={handleKeyDown}
        onFocus={handleFocus}
        onBlur={() => {
          setHasFocus(false);
          onPreviewChange?.(undefined);
        }}
        style={{
          position: 'relative',
          height: 30,
          cursor: dragMs === undefined ? 'pointer' : 'grabbing',
          touchAction: 'none',
          userSelect: 'none',
          borderRadius: token.borderRadiusLG,
          background: `repeating-linear-gradient(135deg, ${token.colorFillSecondary} 0 4px, ${token.colorFillTertiary} 4px 8px)`,
          boxShadow: `inset 0 0 0 1px ${token.colorBorderSecondary}`
        }}
      >
        {timeline.ranges.map((range, index) => (
          <div
            key={index}
            aria-hidden
            style={{
              position: 'absolute',
              top: 0,
              bottom: 0,
              left: `${percentOf(range.startMs)}%`,
              width: `${percentOf(range.endMs) - percentOf(range.startMs)}%`,
              minWidth: 2,
              borderRadius: token.borderRadiusSM,
              background: token.colorPrimary,
              opacity: 0.78,
              pointerEvents: 'none'
            }}
          />
        ))}
        {timeline.ticks.slice(1, -1).map((tick) => (
          <div
            key={tick}
            aria-hidden
            style={{
              position: 'absolute',
              top: 0,
              bottom: 0,
              left: `${percentOf(tick)}%`,
              width: 1,
              background: token.colorBgContainer,
              opacity: 0.45,
              pointerEvents: 'none'
            }}
          />
        ))}
        {selectedSegment && Number.isFinite(selectedStart) && Number.isFinite(selectedEnd) && (
          <div
            aria-hidden
            style={{
              position: 'absolute',
              top: 0,
              bottom: 0,
              left: `${percentOf(selectedStart)}%`,
              width: `${Math.max(0.4, percentOf(selectedEnd) - percentOf(selectedStart))}%`,
              border: `1px solid ${token.colorPrimaryBorder}`,
              borderRadius: token.borderRadiusSM,
              background: token.colorPrimaryActive,
              pointerEvents: 'none'
            }}
          />
        )}
        {previewPercent !== undefined && (
          <>
            <div
              aria-hidden
              style={{
                position: 'absolute',
                top: -2,
                bottom: -2,
                left: `${previewPercent}%`,
                borderLeft: `1px dashed ${token.colorTextTertiary}`,
                pointerEvents: 'none'
              }}
            />
            <div
              aria-hidden
              style={{
                position: 'absolute',
                bottom: 'calc(100% + 4px)',
                left: `${previewPercent}%`,
                transform:
                  previewPercent < 8
                    ? 'translateX(0)'
                    : previewPercent > 92
                      ? 'translateX(-100%)'
                      : 'translateX(-50%)',
                whiteSpace: 'nowrap',
                padding: '2px 7px',
                borderRadius: token.borderRadiusSM,
                background: 'var(--insight-tooltip-bg)',
                color: 'var(--insight-tooltip-text)',
                fontSize: 12,
                pointerEvents: 'none',
                zIndex: 2
              }}
            >
              {previewMs === undefined ? '' : formatClockTimeMs(previewMs)}
              {previewCovered ? ' · 可回放' : ' · 未录制'}
              {dragMs !== undefined ? ' · 松开定位' : ''}
            </div>
          </>
        )}
        {playheadPercent !== undefined && (
          <div
            aria-hidden
            style={{
              position: 'absolute',
              top: -4,
              bottom: -4,
              left: `${playheadPercent}%`,
              width: 2,
              transform: 'translateX(-50%)',
              borderRadius: 1,
              background: token.colorPrimary,
              pointerEvents: 'none'
            }}
          >
            <span
              style={{
                position: 'absolute',
                top: -1,
                left: '50%',
                width: 11,
                height: 11,
                transform: 'translate(-50%, -50%)',
                borderRadius: '50%',
                border: `2px solid ${token.colorPrimary}`,
                background: token.colorBgContainer
              }}
            />
          </div>
        )}
      </div>
      <div aria-hidden style={{ position: 'relative', height: 18, marginTop: 2 }}>
        {timeline.ticks.map((tick, index) => (
          <div key={tick}>
            <span
              style={{
                position: 'absolute',
                top: 0,
                left: `${percentOf(tick)}%`,
                width: 1,
                height: 4,
                transform: 'translateX(-50%)',
                background: token.colorBorder
              }}
            />
            <span
              style={{
                position: 'absolute',
                top: 3,
                left: `${percentOf(tick)}%`,
                transform: labelTransform(index, timeline.ticks.length),
                fontSize: 11,
                lineHeight: '16px',
                whiteSpace: 'nowrap',
                fontVariantNumeric: 'tabular-nums',
                color: token.colorTextSecondary
              }}
            >
              {formatClockTimeMs(tick).slice(0, 5)}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
