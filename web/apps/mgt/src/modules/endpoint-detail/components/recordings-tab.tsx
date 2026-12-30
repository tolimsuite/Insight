import { PauseCircleOutlined, PlayCircleOutlined, ReloadOutlined } from '@ant-design/icons';
import type { ScreenshotListResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import {
  Button,
  Descriptions,
  Empty,
  Select,
  Skeleton,
  Slider,
  Space,
  Spin,
  Typography,
  theme
} from 'antd';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { useScreenshotUrl } from '@/hooks/use-screenshot-url';
import { apiClient } from '@/requests';
import { formatByteSize, groupRecordingFrames } from '@/utils/endpoints';

import { PLAYBACK_INTERVAL_MS, RECORDING_PAGE_SIZE } from '../model';

interface RecordingsTabProps {
  deviceId: string;
}

export function RecordingsTab({ deviceId }: RecordingsTabProps): ReactElement {
  const { token } = theme.useToken();
  const [data, setData] = useState<ScreenshotListResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [selectedGroupKey, setSelectedGroupKey] = useState<string>();
  const [frameIndex, setFrameIndex] = useState(0);
  const [playing, setPlaying] = useState(false);
  const seqRef = useRef(0);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      const seq = ++seqRef.current;
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.endpoints.listEndpointScreenshots({
          id: deviceId,
          kind: 'recording_frame',
          page: 1,
          size: RECORDING_PAGE_SIZE
        });
        if (seq !== seqRef.current) {
          return;
        }
        setData(response.data);
        setError(undefined);
      } catch (reason) {
        if (seq !== seqRef.current) {
          return;
        }
        setError(getApiErrorMessage(reason, '无法加载录像帧。'));
      } finally {
        if (seq === seqRef.current) {
          setLoading(false);
        }
      }
    },
    [deviceId]
  );

  useEffect(() => {
    void load();
  }, [load]);

  const groups = useMemo(() => groupRecordingFrames(data?.items ?? []), [data]);
  const selectedGroup = groups.find((group) => group.key === selectedGroupKey) ?? groups[0];
  const frames = selectedGroup?.frames ?? [];
  const boundedIndex = frames.length === 0 ? 0 : Math.min(frameIndex, frames.length - 1);
  const currentFrame = frames[boundedIndex];
  const image = useScreenshotUrl(deviceId, currentFrame?.id);

  useEffect(() => {
    setFrameIndex(0);
    setPlaying(false);
  }, [selectedGroup?.key]);

  useEffect(() => {
    if (!playing || frames.length <= 1) {
      return;
    }
    const timer = window.setInterval(() => {
      setFrameIndex((value) => Math.min(value + 1, frames.length - 1));
    }, PLAYBACK_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [frames.length, playing]);

  useEffect(() => {
    if (playing && frames.length > 0 && boundedIndex >= frames.length - 1) {
      setPlaying(false);
    }
  }, [boundedIndex, frames.length, playing]);

  useErrorNotification({
    key: 'mgt-endpoint-recording-error',
    title: '录像帧加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-endpoint-recording-image-error',
    title: '录像帧图片加载失败',
    error: image.error,
    onRetry: image.reload
  });

  const togglePlayback = (): void => {
    if (frames.length <= 1) {
      return;
    }
    if (!playing && boundedIndex >= frames.length - 1) {
      setFrameIndex(0);
    }
    setPlaying((value) => !value);
  };

  if (data === undefined && loading) {
    return <Skeleton active paragraph={{ rows: 8 }} />;
  }

  if (!selectedGroup || frames.length === 0) {
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="该终端还没有录像回放帧"
      />
    );
  }

  return (
    <div>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 12,
          marginBottom: 12
        }}
      >
        <Space wrap>
          <Typography.Text type="secondary">选择录像</Typography.Text>
          <Select
            value={selectedGroup.key}
            style={{ minWidth: 260 }}
            options={groups.map((group) => ({
              value: group.key,
              label: `${group.label}（${group.frames.length} 帧）`
            }))}
            onChange={(value: string) => {
              setSelectedGroupKey(value);
              setFrameIndex(0);
              setPlaying(false);
            }}
          />
          {data && data.total > data.items.length ? (
            <Typography.Text type="secondary">
              仅显示最近 {data.items.length} 帧（共 {data.total} 帧）
            </Typography.Text>
          ) : null}
        </Space>
        <Button
          icon={<ReloadOutlined />}
          loading={loading}
          onClick={() => {
            void load();
            image.reload();
          }}
        >
          刷新
        </Button>
      </div>
      <Spin spinning={image.loading}>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            minHeight: 240,
            padding: 12,
            background: token.colorFillTertiary,
            borderRadius: token.borderRadius
          }}
        >
          {image.url ? (
            <img
              src={image.url}
              alt="录像回放帧"
              style={{ display: 'block', maxWidth: '100%', maxHeight: 560, objectFit: 'contain' }}
            />
          ) : (
            <div style={{ minHeight: 200 }} />
          )}
        </div>
      </Spin>
      <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginTop: 12 }}>
        <Button
          icon={playing ? <PauseCircleOutlined /> : <PlayCircleOutlined />}
          disabled={frames.length <= 1}
          onClick={togglePlayback}
        >
          {playing ? '暂停' : '播放'}
        </Button>
        <div style={{ flex: 1, minWidth: 160 }}>
          <Slider
            min={0}
            max={Math.max(frames.length - 1, 0)}
            value={boundedIndex}
            disabled={frames.length <= 1}
            onChange={(value: number) => {
              setPlaying(false);
              setFrameIndex(value);
            }}
          />
        </div>
        <Typography.Text style={{ whiteSpace: 'nowrap' }}>
          {boundedIndex + 1} / {frames.length}
        </Typography.Text>
      </div>
      {currentFrame ? (
        <Descriptions
          column={{ xs: 1, sm: 2 }}
          size="small"
          colon={false}
          style={{ marginTop: 12 }}
        >
          <Descriptions.Item label="拍摄时间">
            {formatDateTime(currentFrame.capturedAt)}
          </Descriptions.Item>
          <Descriptions.Item label="分辨率">
            {currentFrame.width} × {currentFrame.height}
          </Descriptions.Item>
          <Descriptions.Item label="录像标识">
            {currentFrame.recordingId || '未分组'}
          </Descriptions.Item>
          <Descriptions.Item label="图片大小">
            {formatByteSize(currentFrame.byteSize)}
          </Descriptions.Item>
        </Descriptions>
      ) : null}
    </div>
  );
}
