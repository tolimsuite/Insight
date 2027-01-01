import { ReloadOutlined } from '@ant-design/icons';
import { Button, Empty, Spin, Typography, theme } from 'antd';
import mpegts from 'mpegts.js';
import { useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import type { DanmakuEntry } from '../model';
import { DanmakuOverlay } from './danmaku-overlay';
import { DanmakuSettingsPopover } from './danmaku-settings-popover';

type PlaybackState = 'loading' | 'ready' | 'playing' | 'ended' | 'error';

interface RecordingPlayerProps {
  url: string;
  label: string;
  autoPlay: boolean;
  startAtSeconds?: number;
  danmakuMessages?: DanmakuEntry[];
  segmentStartedAt?: string;
  onEnded: () => void;
  onRetry: () => void;
  onTimeUpdate?: (seconds: number) => void;
}

export function RecordingPlayer({
  url,
  label,
  autoPlay,
  startAtSeconds = 0,
  danmakuMessages,
  segmentStartedAt,
  onEnded,
  onRetry,
  onTimeUpdate
}: RecordingPlayerProps): ReactElement {
  const { token } = theme.useToken();
  const videoRef = useRef<HTMLVideoElement>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  const [playbackState, setPlaybackState] = useState<PlaybackState>('loading');
  const [failure, setFailure] = useState('');
  const [frameSize, setFrameSize] = useState({ width: 0, height: 0 });
  const [videoSize, setVideoSize] = useState({ width: 0, height: 0 });
  const [hovering, setHovering] = useState(false);
  const onEndedRef = useRef(onEnded);
  const autoPlayRef = useRef(autoPlay);
  const onTimeUpdateRef = useRef(onTimeUpdate);

  useEffect(() => {
    const frame = frameRef.current;
    if (!frame) {
      return;
    }
    const measure = (): void => {
      const { width, height } = frame.getBoundingClientRect();
      setFrameSize((previous) =>
        previous.width === width && previous.height === height ? previous : { width, height }
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(frame);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    onEndedRef.current = onEnded;
  }, [onEnded]);

  useEffect(() => {
    autoPlayRef.current = autoPlay;
  }, [autoPlay]);

  useEffect(() => {
    onTimeUpdateRef.current = onTimeUpdate;
  }, [onTimeUpdate]);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) {
      return;
    }
    setPlaybackState('loading');
    setFailure('');
    const initialSeek = Math.max(0, startAtSeconds);
    let initialSeekApplied = false;
    const applyInitialSeek = (): void => {
      if (initialSeekApplied || initialSeek <= 0) {
        return;
      }
      if (video.seekable.length === 0) {
        return;
      }
      const seekableEnd = video.seekable.end(video.seekable.length - 1);
      if (initialSeek > seekableEnd) {
        return;
      }
      try {
        video.currentTime = initialSeek;
        if (Math.abs(video.currentTime - initialSeek) < 1 || video.seeking) {
          initialSeekApplied = true;
        }
      } catch {
        // Some media states reject seeking until metadata is ready; loadeddata retries.
      }
    };
    if (!mpegts.isSupported()) {
      setPlaybackState('error');
      setFailure('当前浏览器不支持回放播放。');
      return;
    }

    let player: ReturnType<typeof mpegts.createPlayer> | undefined;
    let timeoutId: number | undefined;
    const clearLoadingTimeout = (): void => {
      if (timeoutId !== undefined) {
        window.clearTimeout(timeoutId);
        timeoutId = undefined;
      }
    };
    const fail = (message: string): void => {
      clearLoadingTimeout();
      setFailure(message);
      setPlaybackState('error');
    };
    const handleReady = (): void => {
      clearLoadingTimeout();
      applyInitialSeek();
      setPlaybackState((previous) => (previous === 'loading' ? 'ready' : previous));
    };
    const handlePlaying = (): void => {
      clearLoadingTimeout();
      setPlaybackState('playing');
    };
    const handleEnded = (): void => {
      setPlaybackState('ended');
      onEndedRef.current();
    };
    const handleVideoError = (): void => {
      fail('回放加载失败，请重试。');
    };
    const handleTimeUpdate = (): void => {
      applyInitialSeek();
      if (Number.isFinite(video.currentTime)) {
        onTimeUpdateRef.current?.(video.currentTime);
      }
    };
    const updateVideoSize = (): void => {
      if (video.videoWidth > 0 && video.videoHeight > 0) {
        setVideoSize((previous) =>
          previous.width === video.videoWidth && previous.height === video.videoHeight
            ? previous
            : { width: video.videoWidth, height: video.videoHeight }
        );
      }
    };
    updateVideoSize();

    video.addEventListener('loadeddata', handleReady);
    video.addEventListener('loadedmetadata', updateVideoSize);
    video.addEventListener('resize', updateVideoSize);
    video.addEventListener('progress', applyInitialSeek);
    video.addEventListener('playing', handlePlaying);
    video.addEventListener('ended', handleEnded);
    video.addEventListener('error', handleVideoError);
    video.addEventListener('timeupdate', handleTimeUpdate);

    try {
      player = mpegts.createPlayer(
        { type: 'mpegts', isLive: false, cors: true, withCredentials: true, url },
        { enableStashBuffer: false, autoCleanupSourceBuffer: true, lazyLoad: false }
      );
      player.attachMediaElement(video);
      player.on(mpegts.Events.ERROR, () => {
        fail('回放加载失败，分段可能已过期，请刷新后重试。');
      });
      timeoutId = window.setTimeout(() => fail('回放加载超时，请重试。'), 20_000);
      player.load();
      if (autoPlayRef.current) {
        const play = player.play();
        if (play) {
          void play.catch(() => {
            clearLoadingTimeout();
            setPlaybackState((previous) => (previous === 'loading' ? 'ready' : previous));
          });
        }
      }
    } catch {
      fail('无法初始化回放播放器。');
    }

    return () => {
      clearLoadingTimeout();
      video.removeEventListener('loadeddata', handleReady);
      video.removeEventListener('loadedmetadata', updateVideoSize);
      video.removeEventListener('resize', updateVideoSize);
      video.removeEventListener('progress', applyInitialSeek);
      video.removeEventListener('playing', handlePlaying);
      video.removeEventListener('ended', handleEnded);
      video.removeEventListener('error', handleVideoError);
      video.removeEventListener('timeupdate', handleTimeUpdate);
      if (player) {
        try {
          player.pause();
          player.unload();
          player.detachMediaElement();
          player.destroy();
        } catch {
          // The media element may already be gone during route cleanup.
        }
      }
    };
  }, [url, startAtSeconds]);

  const content = (() => {
    if (videoSize.width <= 0 || videoSize.height <= 0 || frameSize.width <= 0 || frameSize.height <= 0) {
      return undefined;
    }
    const scale = Math.min(frameSize.width / videoSize.width, frameSize.height / videoSize.height);
    const width = videoSize.width * scale;
    const height = videoSize.height * scale;
    return {
      left: (frameSize.width - width) / 2,
      top: (frameSize.height - height) / 2,
      width,
      height
    };
  })();
  const segmentStartMs = segmentStartedAt ? Date.parse(segmentStartedAt) : Number.NaN;

  return (
    <div
      ref={frameRef}
      onPointerEnter={() => setHovering(true)}
      onPointerLeave={() => setHovering(false)}
      style={{ position: 'relative', width: '100%', height: '100%' }}
    >
      <video
        ref={videoRef}
        controls
        playsInline
        preload="metadata"
        aria-label={label}
        style={{
          display: 'block',
          width: '100%',
          height: '100%',
          objectFit: 'contain',
          background: 'var(--insight-stage-bg)'
        }}
      />
      <DanmakuOverlay
        mode="recording"
        timedMessages={danmakuMessages}
        videoRef={videoRef}
        segmentStartMs={Number.isFinite(segmentStartMs) ? segmentStartMs : 0}
        bounds={content}
        hovering={hovering}
      />
      <DanmakuSettingsPopover mode="recording" />
      {playbackState === 'loading' && (
        <div
          style={{
            position: 'absolute',
            inset: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            flexDirection: 'column',
            gap: 12,
            background: 'var(--insight-stage-bg)'
          }}
        >
          <Spin size="large" />
          <Typography.Text style={{ color: 'var(--insight-stage-text)' }}>正在加载回放…</Typography.Text>
        </div>
      )}
      {playbackState === 'ended' && (
        <div
          style={{
            position: 'absolute',
            inset: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            background: 'var(--insight-stage-bg)'
          }}
        >
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={<span style={{ color: 'var(--insight-stage-text)' }}>本段已播放完毕</span>}
          >
            <Button type="primary" icon={<ReloadOutlined />} onClick={onRetry}>
              重新播放
            </Button>
          </Empty>
        </div>
      )}
      {playbackState === 'error' && (
        <div
          style={{
            position: 'absolute',
            inset: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            background: 'var(--insight-stage-bg)'
          }}
        >
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={<span style={{ color: 'var(--insight-stage-text)' }}>{failure}</span>}
          >
            <Button type="primary" icon={<ReloadOutlined />} onClick={onRetry}>
              重新加载回放
            </Button>
          </Empty>
        </div>
      )}
    </div>
  );
}
