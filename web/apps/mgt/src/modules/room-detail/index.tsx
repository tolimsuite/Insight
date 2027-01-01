import { ArrowLeftOutlined, ReloadOutlined } from '@ant-design/icons';
import type {
  CurrentMonitoringResponse,
  HostLiveAlertResponse,
  HostLiveStatusResponse,
  LiveSessionResponse,
  RecordingRunResponse,
  RoomResponse,
  RoomSnapshotResponse
} from '@insight/api-client';
import {
  formatDateTime,
  formatLiveDuration,
  formatRelativeTime,
  formatViewerCount,
  getApiErrorMessage,
  isApiErrorCode
} from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { Alert, Button, Card, Col, Descriptions, Empty, Row, Skeleton, Table, Tabs, Tag, Tooltip, Typography } from 'antd';
import { Link, useParams } from '@umijs/max';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';
import { useErrorNotification } from '@/components/use-error-notification';
import { DanmakuPanel } from './components/danmaku-panel';

interface DetailData {
  room: RoomResponse;
  status: CurrentMonitoringResponse;
  sessions: LiveSessionResponse[];
  snapshots: RoomSnapshotResponse[];
  runs: RecordingRunResponse[];
  hostLive?: HostLiveStatusResponse;
  alerts: HostLiveAlertResponse[];
  hostLiveDisabled: boolean;
  hostLiveError?: string;
}

const HOST_STATE_LABEL: Record<string, string> = {
  host_present: '主播在席',
  host_absent: '主播不在席',
  unknown: '状态未知'
};

const RUN_STATUS_LABEL: Record<string, string> = {
  running: '录制中',
  completed: '已完成',
  failed: '失败',
  interrupted: '已中断'
};

const RUN_STATUS_COLOR: Record<string, string> = {
  running: 'processing',
  completed: 'success',
  failed: 'error',
  interrupted: 'warning'
};

const ALERT_LABEL: Record<string, string> = {
  host_live_started: '主播在席',
  host_live_ended: '主播离席'
};

function roomName(room: RoomResponse): string {
  return room.displayName?.trim() || room.platformRoomId;
}

export default function RoomDetailPage(): ReactElement {
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const [data, setData] = useState<DetailData>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const hostLiveDisabledRef = useRef(false);

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    if (!id) {
      setError('缺少直播间 ID。');
      setLoading(false);
      return;
    }
    if (showSpinner) {
      setLoading(true);
    }
    try {
      const [roomResponse, statusResponse, sessionsResponse, snapshotsResponse, runsResponse] =
        await Promise.all([
          apiClient.rooms.getRoom({ id }),
          apiClient.monitoring.getCurrentRoomStatus({ id }),
          apiClient.monitoring.listRoomLiveSessions({ id, page: 1, size: 8 }),
          apiClient.monitoring.listRoomSnapshots({ id, page: 1, size: 8 }),
          apiClient.recordings.listRoomRecordingRuns({ id, page: 1, size: 8 })
        ]);

      let hostLive: HostLiveStatusResponse | undefined;
      let alerts: HostLiveAlertResponse[] = [];
      let hostLiveDisabled = hostLiveDisabledRef.current;
      let hostLiveError: string | undefined;
      if (!hostLiveDisabled) {
        const [hostResult, alertResult] = await Promise.allSettled([
          apiClient.hostLive.getHostLiveStatus({ id }),
          apiClient.hostLive.listHostLiveAlerts({ id, page: 1, size: 5 })
        ]);
        if (hostResult.status === 'fulfilled') {
          hostLive = hostResult.value.data;
        } else if (isApiErrorCode(hostResult.reason, 'HOST_LIVE_DISABLED')) {
          hostLiveDisabled = true;
          hostLiveDisabledRef.current = true;
        } else {
          hostLiveError = getApiErrorMessage(hostResult.reason, '无法加载主播在线检测状态。');
        }
        if (alertResult.status === 'fulfilled') {
          alerts = alertResult.value.data.items;
        } else if (!isApiErrorCode(alertResult.reason, 'HOST_LIVE_DISABLED') && !hostLiveError) {
          hostLiveError = getApiErrorMessage(alertResult.reason, '无法加载主播在线检测告警。');
        }
      }

      setData({
        room: roomResponse.data,
        status: statusResponse.data,
        sessions: sessionsResponse.data.items,
        snapshots: snapshotsResponse.data.items,
        runs: runsResponse.data.items,
        hostLive,
        alerts,
        hostLiveDisabled,
        hostLiveError
      });
      setError(undefined);
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法加载直播间详情。'));
    } finally {
      setLoading(false);
    }
  }, [id]);

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(false), 15_000);
    return () => window.clearInterval(timer);
  }, [load]);

  useErrorNotification({
    key: 'mgt-room-detail-error',
    title: '直播间详情加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-room-detail-host-live-error',
    title: '主播在线检测暂不可用',
    error: data?.hostLiveError,
    onRetry: () => void load(),
    type: 'warning'
  });
  useErrorNotification({
    key: 'mgt-room-detail-sampling-error',
    title: '最近一次采样出错',
    error: data?.hostLive?.lastError,
    type: 'warning'
  });

  if (loading && !data) {
    return (
      <PageContainer title="直播间详情">
        <Card><Skeleton active paragraph={{ rows: 6 }} /></Card>
      </PageContainer>
    );
  }

  if (!data) {
    return (
      <PageContainer title="直播间详情">
        <Card>
          <Empty
            description={error ?? '未找到这个直播间。'}
            image={Empty.PRESENTED_IMAGE_SIMPLE}
          >
            <Link to="/rooms"><Button type="primary">返回直播间列表</Button></Link>
          </Empty>
        </Card>
      </PageContainer>
    );
  }

  const { room, status, hostLive } = data;
  const live = status.live;
  const liveTag = live === true ? <Tag color="success">直播中</Tag> : live === false ? <Tag>未开播</Tag> : <Tag>等待首次观测</Tag>;
  const hostState = hostLive?.state ?? undefined;
  const hostTag = hostState ? (
    <Tag color={hostState === 'host_present' ? 'success' : hostState === 'host_absent' ? 'default' : 'warning'}>
      {HOST_STATE_LABEL[hostState] ?? hostState}
    </Tag>
  ) : (
    <Tag>尚无检测</Tag>
  );

  const alertColumns = [
    {
      title: '时间',
      dataIndex: 'occurredAt',
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '类型',
      dataIndex: 'kind',
      render: (value: string) => ALERT_LABEL[value] ?? value
    },
    {
      title: '原因',
      dataIndex: 'reason'
    },
    {
      title: '通知',
      key: 'notification',
      render: (_: unknown, alert: HostLiveAlertResponse) => {
        if (alert.notifiedAt) return <Tag color="success">已通知</Tag>;
        if (alert.notificationAttempts > 0) {
          return <Tag color="warning">已尝试 {alert.notificationAttempts} 次</Tag>;
        }
        return <Tag>无需通知</Tag>;
      }
    }
  ];

  return (
    <PageContainer
      title={roomName(room)}
      subTitle={`抖音 · 房间 ${room.platformRoomId}`}
      extra={[
        <Button key="back" icon={<ArrowLeftOutlined />}><Link to="/rooms">返回列表</Link></Button>,
        <Button key="refresh" icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>刷新</Button>
      ]}
    >
      <Tabs
        defaultActiveKey="monitor"
        items={[
          {
            key: 'monitor',
            label: '当前监控',
            children: (
              <>
                <Row gutter={[16, 16]}>
                  <Col xs={24} lg={10}>
                    <Card title="当前直播状态">
                      <Descriptions column={{ xs: 1, sm: 2 }} size="small" colon={false}>
                        <Descriptions.Item label="状态">{liveTag}</Descriptions.Item>
                        <Descriptions.Item label="观众数">{formatViewerCount(status.viewerCount)}</Descriptions.Item>
                        <Descriptions.Item label="开播时间">
                          {status.liveStartedAt ? formatDateTime(status.liveStartedAt) : '—'}
                        </Descriptions.Item>
                        <Descriptions.Item label="已开播时长">
                          {formatLiveDuration(status.liveStartedAt)}
                        </Descriptions.Item>
                        <Descriptions.Item label="最近观测">
                          <Tooltip title={formatDateTime(status.capturedAt)}>
                            <span>{formatRelativeTime(status.capturedAt)}</span>
                          </Tooltip>
                        </Descriptions.Item>
                        <Descriptions.Item label="当前场次">
                          {status.liveSessionId ?? '—'}
                        </Descriptions.Item>
                      </Descriptions>
                    </Card>
                  </Col>
                  <Col xs={24} lg={14}>
                    <Card title="主播在线检测">
                      {data.hostLiveDisabled ? (
                        <Alert
                          type="info"
                          showIcon
                          title="主播在线检测未启用"
                          description="人脸框检测由服务端强制开启：检测到人脸框时显示主播在席。"
                        />
                      ) : hostLive ? (
                        <>
                          <Descriptions column={{ xs: 1, sm: 2 }} size="small" colon={false}>
                            <Descriptions.Item label="在席状态">{hostTag}</Descriptions.Item>
                            <Descriptions.Item label="最近采样">
                              <Tooltip title={formatDateTime(hostLive.lastSampleAt)}>
                                <span>{formatRelativeTime(hostLive.lastSampleAt)}</span>
                              </Tooltip>
                            </Descriptions.Item>
                            <Descriptions.Item label="连续在席次数">{hostLive.consecutivePresent}</Descriptions.Item>
                            <Descriptions.Item label="连续离席次数">{hostLive.consecutiveAbsent}</Descriptions.Item>
                            <Descriptions.Item label="最近检测到的人脸框">{hostLive.lastMatchedFaces ?? '—'}</Descriptions.Item>
                          </Descriptions>
                        </>
                      ) : (
                        <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="还没有主播在线检测结果" />
                      )}
                    </Card>
                  </Col>
                </Row>

                <Row gutter={[16, 16]} style={{ marginTop: 16 }}>
                  <Col xs={24} xl={12}>
                    <Card title="最近主播状态告警">
                      <Table<HostLiveAlertResponse>
                        rowKey="id"
                        size="small"
                        pagination={false}
                        dataSource={data.alerts}
                        columns={alertColumns}
                        locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无告警记录" /> }}
                      />
                    </Card>
                  </Col>
                  <Col xs={24} xl={12}>
                    <Card title="直播间信息">
                      <Descriptions column={1} size="small" colon={false}>
                        <Descriptions.Item label="平台">{room.platform === 'douyin' ? '抖音' : room.platform}</Descriptions.Item>
                        <Descriptions.Item label="房间编号">{room.platformRoomId}</Descriptions.Item>
                        <Descriptions.Item label="监控">{room.enabled ? <Tag color="success">已开启</Tag> : <Tag>已停用</Tag>}</Descriptions.Item>
                        <Descriptions.Item label="轮询间隔">{room.pollIntervalSecs} 秒</Descriptions.Item>
                        <Descriptions.Item label="直播间链接">
                          {room.roomUrl ? <a href={room.roomUrl} target="_blank" rel="noreferrer">{room.roomUrl}</a> : '—'}
                        </Descriptions.Item>
                        <Descriptions.Item label="更新时间">{formatDateTime(room.updatedAt)}</Descriptions.Item>
                        <Descriptions.Item label="房间 ID"><Typography.Text copyable>{room.id}</Typography.Text></Descriptions.Item>
                      </Descriptions>
                    </Card>
                  </Col>
                </Row>
              </>
            )
          },
          {
            key: 'sessions',
            label: `开播记录（${data.sessions.length}）`,
            children: (
              <Card>
                <Table<LiveSessionResponse>
                  rowKey="id"
                  size="small"
                  pagination={false}
                  dataSource={data.sessions}
                  locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无开播记录" /> }}
                  scroll={{ x: 760 }}
                  columns={[
                    { title: '开播时间', dataIndex: 'startedAt', render: (value: string) => formatDateTime(value) },
                    { title: '最后观测在线', dataIndex: 'lastSeenLiveAt', render: (value: string) => formatDateTime(value) },
                    { title: '结束时间', dataIndex: 'endedAt', render: (value: string | null | undefined) => value ? formatDateTime(value) : <Tag color="processing">进行中</Tag> },
                    { title: '场次 ID', dataIndex: 'id', ellipsis: true }
                  ]}
                />
              </Card>
            )
          },
          {
            key: 'snapshots',
            label: `状态快照（${data.snapshots.length}）`,
            children: (
              <Card>
                <Table<RoomSnapshotResponse>
                  rowKey="id"
                  size="small"
                  pagination={false}
                  dataSource={data.snapshots}
                  locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无状态快照" /> }}
                  scroll={{ x: 700 }}
                  columns={[
                    { title: '观测时间', dataIndex: 'capturedAt', render: (value: string) => formatDateTime(value) },
                    { title: '状态', dataIndex: 'status', render: (value: string) => value === 'live' ? <Tag color="success">直播中</Tag> : <Tag>未开播</Tag> },
                    { title: '观众数', dataIndex: 'viewerCount', render: (value: number | null | undefined) => formatViewerCount(value) },
                    { title: '直播场次', dataIndex: 'liveSessionId', ellipsis: true, render: (value: string | null | undefined) => value ?? '—' }
                  ]}
                />
              </Card>
            )
          },
          {
            key: 'recordings',
            label: `录制记录（${data.runs.length}）`,
            children: (
              <Card>
                <Table<RecordingRunResponse>
                  rowKey="id"
                  size="small"
                  pagination={false}
                  dataSource={data.runs}
                  locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无录制记录" /> }}
                  scroll={{ x: 800 }}
                  columns={[
                    { title: '开始时间', dataIndex: 'startedAt', render: (value: string) => formatDateTime(value) },
                    { title: '结束时间', dataIndex: 'endedAt', render: (value: string | null | undefined) => value ? formatDateTime(value) : '—' },
                    { title: '状态', dataIndex: 'status', render: (value: string) => <Tag color={RUN_STATUS_COLOR[value] ?? 'default'}>{RUN_STATUS_LABEL[value] ?? value}</Tag> },
                    { title: '退出码', dataIndex: 'exitCode', render: (value: number | null | undefined) => value ?? '—' },
                    { title: '失败原因', dataIndex: 'failure', render: (value: string | null | undefined) => value ?? '—' }
                  ]}
                />
              </Card>
            )
          },
          {
            key: 'danmaku',
            label: '弹幕与导出',
            children: <DanmakuPanel roomId={id} sessions={data.sessions} />
          }
        ]}
      />
    </PageContainer>
  );
}
