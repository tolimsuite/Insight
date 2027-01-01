import { ReloadOutlined } from '@ant-design/icons';
import type { AnalysisBoundingBoxResponse } from '@insight/api-client';
import { Button, Empty, Spin, Typography, theme } from 'antd';
import mpegts from 'mpegts.js';
import { useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useLiveDanmaku } from '../hooks/use-live-danmaku';
import { DanmakuOverlay } from './danmaku-overlay';
import { DanmakuSettingsPopover } from './danmaku-settings-popover';

interface LivePlayerProps {
  roomId: string;
  url: string;
  label: string;
  faceBoxes?: AnalysisBoundingBoxResponse[];
  onRetry: () => void;
}

type PlaybackState = 'loading' | 'playing' | 'error';

function clampUnit(value: number): number {
  return Number.isFinite(value) ? Math.max(0, Math.min(1, value)) : 0;
}

export function LivePlayer({
  roomId,
  url,
  label,
  faceBoxes = [],
  onRetry
}: LivePlayerProps): ReactElement {
  const { token } = theme.useToken();
  const videoRef = useRef<HTMLVideoElement>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  const [playbackState, setPlaybackState] = useState<PlaybackState>('loading');
  const [failure, setFailure] = useState('');
  const [frameSize, setFrameSize] = useState({ width: 0, height: 0 });
  const [videoSize, setVideoSize] = useState({ width: 0, height: 0 });
  const [hovering, setHovering] = useState(false);
  const liveDanmaku = useLiveDanmaku(roomId, true);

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
    const video = videoRef.current;
    if (!video) {
      return;
    }
    setPlaybackState('loading');
    setFailure('');
    if (!mpegts.isSupported()) {
      setPlaybackState('error');
      setFailure('当前浏览器不支持直播画面播放。');
      return;
    }

    let player: ReturnType<typeof mpegts.createPlayer> | undefined;
    let timeoutId: number | undefined;
    const fail = (message: string): void => {
      if (timeoutId !== undefined) {
        window.clearTimeout(timeoutId);
      }
      setFailure(message);
      setPlaybackState('error');
    };
    const handlePlaying = (): void => {
      if (timeoutId !== undefined) {
        window.clearTimeout(timeoutId);
      }
      setPlaybackState('playing');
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
    video.addEventListener('playing', handlePlaying);
    video.addEventListener('loadedmetadata', updateVideoSize);
    video.addEventListener('resize', updateVideoSize);
    updateVideoSize();

    try {
      player = mpegts.createPlayer(
        { type: 'flv', isLive: true, cors: true, url },
        {
          enableStashBuffer: false,
          liveBufferLatencyChasing: true,
          autoCleanupSourceBuffer: true
        }
      );
      player.attachMediaElement(video);
      player.on(mpegts.Events.ERROR, () => {
        fail('直播画面加载失败，可能是直播流地址已更新。');
      });
      timeoutId = window.setTimeout(() => {
        fail('直播画面加载超时，请重新获取直播流。');
      }, 15_000);
      player.load();
      const play = player.play();
      if (play) {
        void play.catch(() => {
          fail('浏览器阻止了直播画面自动播放，请点击重试。');
        });
      }
    } catch {
      fail('无法初始化直播画面播放器。');
    }

    return () => {
      if (timeoutId !== undefined) {
        window.clearTimeout(timeoutId);
      }
      video.removeEventListener('playing', handlePlaying);
      video.removeEventListener('loadedmetadata', updateVideoSize);
      video.removeEventListener('resize', updateVideoSize);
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
  }, [url]);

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
        muted
        playsInline
        aria-label={label}
        style={{ display: 'block', width: '100%', height: '100%', objectFit: 'contain' }}
      />
      {playbackState === 'playing' &&
        content &&
        faceBoxes.map((box, index) => {
          const x1 = clampUnit(box.x1);
          const y1 = clampUnit(box.y1);
          const x2 = clampUnit(box.x2);
          const y2 = clampUnit(box.y2);
          if (x2 <= x1 || y2 <= y1) {
            return null;
          }
          return (
            <div
              key={index}
              aria-hidden
              style={{
                position: 'absolute',
                left: 0,
                top: 0,
                width: Math.max(1, (x2 - x1) * content.width),
                height: Math.max(1, (y2 - y1) * content.height),
                transform: `translate3d(${content.left + x1 * content.width}px, ${content.top + y1 * content.height}px, 0)`,
                transition: 'transform 450ms cubic-bezier(0.22, 1, 0.36, 1)',
                border: `2px solid ${token.colorPrimary}`,
                borderRadius: token.borderRadiusSM,
                boxShadow: `0 0 0 1px ${token.colorBgContainer}, 0 8px 24px ${token.colorPrimaryBorder}`,
                pointerEvents: 'none'
              }}
            >
              <span
                style={{
                  position: 'absolute',
                  top: 4,
                  left: 4,
                  padding: '1px 6px',
                  borderRadius: token.borderRadiusSM,
                  background: token.colorPrimary,
                  color: 'var(--insight-on-accent)',
                  fontSize: 11,
                  lineHeight: '18px',
                  whiteSpace: 'nowrap'
                }}
              >
                人脸 {index + 1}
              </span>
            </div>
          );
        })}
      {playbackState === 'playing' && content && (
        <DanmakuOverlay
          mode="live"
          liveMessages={liveDanmaku.messages}
          bounds={content}
          hovering={hovering}
        />
      )}
      <DanmakuSettingsPopover mode="live" connectionState={liveDanmaku.connectionState} />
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
          <Typography.Text style={{ color: 'var(--insight-stage-text)' }}>
            正在加载直播画面…
          </Typography.Text>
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
            description={
              <span style={{ color: 'var(--insight-stage-text)' }}>{failure}</span>
            }
          >
            <Button type="primary" icon={<ReloadOutlined />} onClick={onRetry}>
              重新获取直播流
            </Button>
          </Empty>
        </div>
      )}
    </div>
  );
}
