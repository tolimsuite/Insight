import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties, ReactElement, RefObject } from 'react';

import { useDanmakuSettings } from '../hooks/use-danmaku-settings';
import { usePrefersReducedMotion } from '../hooks/use-prefers-reduced-motion';
import {
  DANMAKU_MAX_ACTIVE_ITEMS,
  DANMAKU_MERGE_WINDOW_MS,
  buildDanmakuSchedule,
  danmakuAnimationDurationMs,
  estimateDanmakuTextWidth,
  isDanmakuBlocked,
  lowerBoundDanmakuSchedule,
  truncateDanmakuContent
} from '../model';
import type { DanmakuEntry, DanmakuKind, DanmakuScheduleEntry } from '../model';
import '../danmaku.css';

const MAX_LIVE_BATCH = 40;
const MAX_RECORDING_PER_FRAME = 10;
const FIXED_ITEM_LIFETIME_MS = 4_200;
const LIVE_CLUSTER_STALE_MS = 60_000;
const RECORDING_STALE_MS = 2_000;

export interface DanmakuOverlayBounds {
  left: number;
  top: number;
  width: number;
  height: number;
}

interface DanmakuOverlayProps {
  mode: 'live' | 'recording';
  liveMessages?: DanmakuEntry[];
  timedMessages?: DanmakuEntry[];
  videoRef?: RefObject<HTMLVideoElement | null>;
  segmentStartMs?: number;
  bounds?: DanmakuOverlayBounds | null;
  hovering?: boolean;
}

interface ActiveDanmakuItem {
  key: string;
  clusterKey: string;
  content: string;
  kind: DanmakuKind;
  color?: string;
  repeatCount: number;
  lane: number;
  textWidthPx: number;
  fixed: boolean;
}

interface LiveCluster {
  count: number;
  lastMs: number;
}

export function DanmakuOverlay({
  mode,
  liveMessages,
  timedMessages,
  videoRef,
  segmentStartMs,
  bounds,
  hovering = false
}: DanmakuOverlayProps): ReactElement | null {
  const settings = useDanmakuSettings();
  const reducedMotion = usePrefersReducedMotion();
  const rootRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [activeItems, setActiveItems] = useState<ActiveDanmakuItem[]>([]);
  const activeRef = useRef<ActiveDanmakuItem[]>([]);
  const nextItemKeyRef = useRef(0);
  const nextLaneRef = useRef(0);
  const processedIdsRef = useRef<Set<string>>(new Set());
  const liveClustersRef = useRef<Map<string, LiveCluster>>(new Map());
  const removalTimersRef = useRef<Map<string, number>>(new Map());
  const cursorRef = useRef(0);
  const lastVideoMsRef = useRef<number | undefined>(undefined);
  const videoPausedRef = useRef(false);
  const [videoPaused, setVideoPaused] = useState(false);

  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const reducedMotionRef = useRef(reducedMotion);
  reducedMotionRef.current = reducedMotion;
  const sizeRef = useRef(size);
  sizeRef.current = size;

  const commitActive = useCallback(
    (updater: (previous: ActiveDanmakuItem[]) => ActiveDanmakuItem[]): void => {
      const next = updater(activeRef.current);
      if (next === activeRef.current) {
        return;
      }
      activeRef.current = next;
      setActiveItems(next);
    },
    []
  );

  const clearRemovalTimer = useCallback((key: string): void => {
    const timer = removalTimersRef.current.get(key);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      removalTimersRef.current.delete(key);
    }
  }, []);

  const clearAllRemovalTimers = useCallback((): void => {
    for (const timer of removalTimersRef.current.values()) {
      window.clearTimeout(timer);
    }
    removalTimersRef.current.clear();
  }, []);

  const removeItem = useCallback(
    (key: string): void => {
      clearRemovalTimer(key);
      commitActive((previous) => {
        if (!previous.some((item) => item.key === key)) {
          return previous;
        }
        return previous.filter((item) => item.key !== key);
      });
    },
    [clearRemovalTimer, commitActive]
  );

  const scheduleRemoval = useCallback(
    (key: string): void => {
      if (removalTimersRef.current.has(key)) {
        return;
      }
      const timer = window.setTimeout(() => {
        removalTimersRef.current.delete(key);
        removeItem(key);
      }, FIXED_ITEM_LIFETIME_MS);
      removalTimersRef.current.set(key, timer);
    },
    [removeItem]
  );

  useEffect(
    () => () => {
      clearAllRemovalTimers();
    },
    [clearAllRemovalTimers]
  );

  const createActiveItem = useCallback(
    (input: {
      clusterKey: string;
      content: string;
      kind: DanmakuKind;
      color?: string;
      repeatCount: number;
    }): ActiveDanmakuItem => {
      const currentSettings = settingsRef.current;
      const currentSize = sizeRef.current;
      const fontSize = currentSettings.fontSize;
      const lineHeight = fontSize * 1.6;
      const measuredHeight =
        currentSize.height > 0 ? currentSize.height : Math.max(120, 360 * currentSettings.area);
      const laneCount = Math.max(1, Math.floor(measuredHeight / lineHeight));
      const lane = nextLaneRef.current % laneCount;
      nextLaneRef.current += 1;
      const displayContent = truncateDanmakuContent(input.content);
      const textWidthPx = estimateDanmakuTextWidth(
        displayContent,
        fontSize,
        input.repeatCount
      );
      const fixed =
        reducedMotionRef.current || input.kind === 'top' || input.kind === 'bottom';
      const item: ActiveDanmakuItem = {
        key: `danmaku-item-${nextItemKeyRef.current}`,
        clusterKey: input.clusterKey,
        content: displayContent,
        kind: input.kind,
        repeatCount: input.repeatCount,
        lane,
        textWidthPx,
        fixed,
        ...(input.color ? { color: input.color } : {})
      };
      nextItemKeyRef.current += 1;
      return item;
    },
    []
  );

  const appendItems = useCallback(
    (items: ActiveDanmakuItem[]): void => {
      if (items.length === 0) {
        return;
      }
      const combined = [...activeRef.current, ...items];
      const dropped =
        combined.length > DANMAKU_MAX_ACTIVE_ITEMS
          ? combined.slice(0, combined.length - DANMAKU_MAX_ACTIVE_ITEMS)
          : [];
      const next =
        combined.length > DANMAKU_MAX_ACTIVE_ITEMS
          ? combined.slice(combined.length - DANMAKU_MAX_ACTIVE_ITEMS)
          : combined;
      for (const item of dropped) {
        clearRemovalTimer(item.key);
      }
      commitActive(() => next);
      for (const item of items) {
        if (item.fixed && next.some((candidate) => candidate.key === item.key)) {
          scheduleRemoval(item.key);
        }
      }
    },
    [clearRemovalTimer, commitActive, scheduleRemoval]
  );

  // Measure the overlay so scrolling distances and lanes follow the video stage.
  useEffect(() => {
    const element = rootRef.current;
    if (!element) {
      return;
    }
    const measure = (): void => {
      const rect = element.getBoundingClientRect();
      setSize((previous) =>
        previous.width === rect.width && previous.height === rect.height
          ? previous
          : { width: rect.width, height: rect.height }
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [
    bounds === null,
    bounds?.left,
    bounds?.top,
    bounds?.width,
    bounds?.height,
    settings.area
  ]);

  useEffect(() => {
    if (settings.visible) {
      return;
    }
    clearAllRemovalTimers();
    commitActive(() => []);
  }, [clearAllRemovalTimers, commitActive, settings.visible]);

  useEffect(() => {
    if (!reducedMotion) {
      return;
    }
    const current = activeRef.current;
    if (current.length === 0) {
      return;
    }
    const next = current.map((item) => ({ ...item, fixed: true }));
    commitActive(() => next);
    for (const item of next) {
      scheduleRemoval(item.key);
    }
  }, [commitActive, reducedMotion, scheduleRemoval]);

  // Live stream ingestion with bounded active items and duplicate merging.
  useEffect(() => {
    if (mode !== 'live') {
      return;
    }
    const incoming = liveMessages ?? [];
    if (incoming.length === 0) {
      processedIdsRef.current.clear();
      liveClustersRef.current.clear();
      clearAllRemovalTimers();
      commitActive(() => []);
      return;
    }
    const fresh: DanmakuEntry[] = [];
    for (const entry of incoming) {
      if (processedIdsRef.current.has(entry.id)) {
        continue;
      }
      processedIdsRef.current.add(entry.id);
      fresh.push(entry);
    }
    if (processedIdsRef.current.size > 1_000) {
      processedIdsRef.current = new Set(incoming.map((entry) => entry.id));
    }
    if (fresh.length === 0) {
      return;
    }
    const currentSettings = settingsRef.current;
    if (!currentSettings.visible) {
      return;
    }
    const selected = fresh.length > MAX_LIVE_BATCH ? fresh.slice(-MAX_LIVE_BATCH) : fresh;
    const now = Date.now();
    const clusters = liveClustersRef.current;
    for (const [key, cluster] of clusters) {
      if (Math.abs(now - cluster.lastMs) > LIVE_CLUSTER_STALE_MS) {
        clusters.delete(key);
      }
    }
    const working = [...activeRef.current];
    const newItems: ActiveDanmakuItem[] = [];
    let changed = false;

    for (const entry of selected) {
      if (isDanmakuBlocked(entry, currentSettings)) {
        continue;
      }
      const timeMs = Number.isFinite(entry.receivedAtMs) ? entry.receivedAtMs : now;
      let repeatCount = 1;
      if (currentSettings.mergeDuplicates) {
        const existingCluster = clusters.get(entry.content);
        if (
          existingCluster &&
          Math.abs(timeMs - existingCluster.lastMs) <= DANMAKU_MERGE_WINDOW_MS
        ) {
          existingCluster.count += 1;
          existingCluster.lastMs = timeMs;
          repeatCount = existingCluster.count;
          const activeIndex = working.findIndex(
            (item) => item.clusterKey === entry.content
          );
          if (activeIndex >= 0) {
            const active = working[activeIndex];
            working[activeIndex] = {
              ...active,
              repeatCount,
              textWidthPx: estimateDanmakuTextWidth(
                active.content,
                currentSettings.fontSize,
                repeatCount
              )
            };
            changed = true;
            continue;
          }
        } else {
          clusters.set(entry.content, { count: 1, lastMs: timeMs });
          repeatCount = 1;
        }
      }
      const item = createActiveItem({
        clusterKey: entry.content,
        content: entry.content,
        kind: entry.kind,
        color: entry.color,
        repeatCount
      });
      newItems.push(item);
      working.push(item);
      changed = true;
    }

    if (!changed) {
      return;
    }
    const overflow =
      working.length > DANMAKU_MAX_ACTIVE_ITEMS
        ? working.slice(0, working.length - DANMAKU_MAX_ACTIVE_ITEMS)
        : [];
    const next =
      working.length > DANMAKU_MAX_ACTIVE_ITEMS
        ? working.slice(working.length - DANMAKU_MAX_ACTIVE_ITEMS)
        : working;
    for (const item of overflow) {
      clearRemovalTimer(item.key);
    }
    commitActive(() => next);
    for (const item of newItems) {
      if (item.fixed && next.some((candidate) => candidate.key === item.key)) {
        scheduleRemoval(item.key);
      }
    }
  }, [
    clearAllRemovalTimers,
    clearRemovalTimer,
    commitActive,
    createActiveItem,
    liveMessages,
    mode,
    scheduleRemoval
  ]);

  const blockedKindsKey = settings.blockedKinds.join(',');
  const timedSchedule = useMemo<DanmakuScheduleEntry[]>(() => {
    if (mode !== 'recording') {
      return [];
    }
    return buildDanmakuSchedule(timedMessages ?? [], settings);
    // Only the filtering/merging fields affect the schedule; visual sliders must not reset it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    blockedKindsKey,
    mode,
    settings.blockedKeywordsText,
    settings.blockedUsernamesText,
    settings.mergeDuplicates,
    timedMessages
  ]);

  const scheduleRef = useRef<DanmakuScheduleEntry[]>([]);
  scheduleRef.current = timedSchedule;

  useEffect(() => {
    if (mode !== 'recording') {
      return;
    }
    const video = videoRef?.current;
    const startMs = segmentStartMs ?? 0;
    const currentMs =
      video && Number.isFinite(video.currentTime)
        ? startMs + Math.max(0, video.currentTime) * 1000
        : startMs;
    cursorRef.current = lowerBoundDanmakuSchedule(timedSchedule, currentMs);
    lastVideoMsRef.current = currentMs;
    clearAllRemovalTimers();
    commitActive(() => []);
  }, [
    clearAllRemovalTimers,
    commitActive,
    mode,
    segmentStartMs,
    timedSchedule,
    videoRef
  ]);

  const emitRecordingDue = useCallback(
    (currentMs: number): void => {
      const currentSettings = settingsRef.current;
      const schedule = scheduleRef.current;
      if (!currentSettings.visible) {
        cursorRef.current = lowerBoundDanmakuSchedule(schedule, currentMs);
        return;
      }
      let cursor = cursorRef.current;
      if (cursor >= schedule.length) {
        return;
      }
      const newItems: ActiveDanmakuItem[] = [];
      while (cursor < schedule.length && schedule[cursor].receivedAtMs <= currentMs) {
        const entry = schedule[cursor];
        if (currentMs - entry.receivedAtMs > RECORDING_STALE_MS) {
          cursor += 1;
          continue;
        }
        if (newItems.length >= MAX_RECORDING_PER_FRAME) {
          break;
        }
        newItems.push(
          createActiveItem({
            clusterKey: entry.id,
            content: entry.content,
            kind: entry.kind,
            color: entry.color,
            repeatCount: entry.repeatCount
          })
        );
        cursor += 1;
      }
      cursorRef.current = cursor;
      if (newItems.length > 0) {
        appendItems(newItems);
      }
    },
    [appendItems, createActiveItem]
  );

  // Recording playback clock: emit due messages, reset on seek, pause with the video.
  useEffect(() => {
    if (mode !== 'recording') {
      return;
    }
    const video = videoRef?.current;
    if (!video) {
      return;
    }
    const startMs = segmentStartMs ?? 0;
    let frame = 0;
    const resetAt = (currentMs: number): void => {
      cursorRef.current = lowerBoundDanmakuSchedule(scheduleRef.current, currentMs);
      lastVideoMsRef.current = currentMs;
      clearAllRemovalTimers();
      commitActive(() => []);
    };
    const handleSeek = (): void => {
      resetAt(startMs + Math.max(0, video.currentTime) * 1000);
    };
    const tick = (): void => {
      frame = requestAnimationFrame(tick);
      const element = videoRef?.current;
      if (!element) {
        return;
      }
      const currentMs = startMs + Math.max(0, element.currentTime) * 1000;
      const paused = element.paused;
      if (paused !== videoPausedRef.current) {
        videoPausedRef.current = paused;
        setVideoPaused(paused);
      }
      const previousMs = lastVideoMsRef.current;
      if (
        previousMs !== undefined &&
        (currentMs < previousMs - 750 || currentMs > previousMs + 2_500)
      ) {
        resetAt(currentMs);
      }
      lastVideoMsRef.current = currentMs;
      if (!paused) {
        emitRecordingDue(currentMs);
      }
    };
    video.addEventListener('seeking', handleSeek);
    video.addEventListener('seeked', handleSeek);
    frame = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(frame);
      video.removeEventListener('seeking', handleSeek);
      video.removeEventListener('seeked', handleSeek);
    };
  }, [
    clearAllRemovalTimers,
    commitActive,
    emitRecordingDue,
    mode,
    segmentStartMs,
    videoRef
  ]);

  if (bounds === null) {
    return null;
  }

  const area = settings.area;
  const rootStyle: CSSProperties = {
    position: 'absolute',
    overflow: 'hidden',
    pointerEvents: 'none',
    zIndex: 2,
    visibility: settings.visible ? 'visible' : 'hidden',
    ...(bounds
      ? {
          left: bounds.left,
          top: bounds.top,
          width: bounds.width,
          height: Math.max(0, bounds.height * area)
        }
      : {
          left: 0,
          top: 0,
          width: '100%',
          height: `${area * 100}%`
        })
  };

  const distancePx = size.width > 0 ? size.width : bounds?.width ?? 320;
  const areaHeight =
    size.height > 0 ? size.height : bounds ? Math.max(0, bounds.height * area) : 360 * area;
  const laneStep = settings.fontSize * 1.6;
  const maxTop = Math.max(0, areaHeight - settings.fontSize * 1.4);
  const paused =
    !reducedMotion &&
    ((settings.hoverPause && hovering) || (mode === 'recording' && videoPaused));

  return (
    <div ref={rootRef} className="visual-danmaku" aria-hidden="true" style={rootStyle}>
      {activeItems.map((item) => {
        const itemFixed = item.fixed || reducedMotion;
        const top = Math.min(item.lane * laneStep, maxTop);
        const durationMs = danmakuAnimationDurationMs(
          distancePx,
          item.textWidthPx,
          settings.speed
        );
        const color =
          item.kind === 'color' && item.color
            ? item.color
            : item.kind === 'superchat'
              ? 'var(--insight-accent)'
              : 'var(--insight-stage-text)';
        const positionStyle: CSSProperties =
          itemFixed && item.kind === 'bottom'
            ? { bottom: top, left: '50%', transform: 'translateX(-50%)' }
            : itemFixed
              ? { top, left: '50%', transform: 'translateX(-50%)' }
              : { top, left: '100%' };
        const itemStyle = {
          ...positionStyle,
          fontSize: settings.fontSize,
          lineHeight: `${Math.round(settings.fontSize * 1.25)}px`,
          opacity: settings.opacity,
          color,
          fontWeight: item.kind === 'superchat' ? 700 : 500,
          animationDuration: `${durationMs}ms`,
          animationPlayState: paused ? 'paused' : 'running',
          '--visual-danmaku-distance': `${distancePx}px`
        } as CSSProperties;
        return (
          <span
            key={item.key}
            className={`visual-danmaku__item ${
              itemFixed ? 'visual-danmaku__item--fixed' : 'visual-danmaku__item--scroll'
            }`}
            style={itemStyle}
            onAnimationEnd={itemFixed ? undefined : () => removeItem(item.key)}
          >
            {item.content}
            {item.repeatCount > 1 && (
              <span className="visual-danmaku__count">×{item.repeatCount}</span>
            )}
          </span>
        );
      })}
    </div>
  );
}
