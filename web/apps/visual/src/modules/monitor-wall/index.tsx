import {
  CheckOutlined,
  ClockCircleOutlined,
  EyeOutlined,
  FilterOutlined,
  HistoryOutlined,
  LinkOutlined,
  RadarChartOutlined,
  ReloadOutlined,
  SearchOutlined,
  VideoCameraOutlined
} from '@ant-design/icons';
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
  formatLiveClock,
  formatLiveDuration,
  formatRelativeTime,
  formatViewerCount,
  fetchRoomOverviews,
  getApiErrorMessage,
  isApiErrorCode
} from '@insight/site-utils';
import type { RoomOverview } from '@insight/site-utils';
import {
  Alert,
  Badge,
  Button,
  Card,
  Col,
  Descriptions,
  Drawer,
  Dropdown,
  Empty,
  Flex,
  Grid,
  Input,
  List,
  Row,
  Skeleton,
  Space,
  Spin,
  Table,
  Tabs,
  Tag,
  Tooltip,
  Typography,
  theme
} from 'antd';
import { Link, useLocation, useNavigate, useParams } from '@umijs/max';
import { ProLayout } from '@ant-design/pro-components';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties, ReactElement, ReactNode } from 'react';

import { UserMenu } from '@/components/user-menu';
import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';
import { LivePlayer } from './components/live-player';
import { RecordingReplay } from './components/recording-replay';
import { useCurrentRoomStatus } from './hooks/use-current-room-status';
import { useHostLiveTracking } from './hooks/use-host-live-tracking';
import { RUN_STATUS_COLOR, RUN_STATUS_LABEL } from './model';

type StatusFilter = 'all' | 'live' | 'offline' | 'unknown';
type RoomState = Exclude<StatusFilter, 'all'>;

const STATE_LABEL: Record<RoomState, string> = {
  live: '直播中',
  offline: '未直播',
  unknown: '暂无观测'
};

const FILTER_LABEL: Record<StatusFilter, string> = {
  all: '全部',
  live: '直播中',
  offline: '未直播',
  unknown: '暂无观测'
};

const FILTER_KEYS: StatusFilter[] = ['all', 'live', 'offline', 'unknown'];

const HOST_STATE_LABEL: Record<string, string> = {
  host_present: '主播在席',
  host_absent: '主播不在席',
  unknown: '状态未知'
};

const ALERT_LABEL: Record<string, string> = {
  host_live_started: '主播在席',
  host_live_ended: '主播离席'
};

interface DetailData {
  room: RoomResponse;
  status: CurrentMonitoringResponse;
  sessions: LiveSessionResponse[];
  snapshots: RoomSnapshotResponse[];
  runs: RecordingRunResponse[];
  sessionTotal: number;
  snapshotTotal: number;
  recordingTotal: number;
  hostLive?: HostLiveStatusResponse;
  alerts: HostLiveAlertResponse[];
  alertTotal: number;
  hostLiveDisabled: boolean;
  hostLiveError?: string;
}

function roomName(room: RoomResponse): string {
  return room.displayName?.trim() || room.platformRoomId;
}

function roomState(item: RoomOverview): RoomState {
  if (item.status?.live === true) {
    return 'live';
  }
  if (item.status?.live === false) {
    return 'offline';
  }
  return 'unknown';
}

function stateTagColor(state: RoomState): string {
  return state === 'live' ? 'success' : state === 'unknown' ? 'warning' : 'default';
}

function SummaryMetric({ label, value }: { label: string; value: ReactNode }): ReactElement {
  return (
    <div>
      <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12, lineHeight: '18px' }}>
        {label}
      </Typography.Text>
      <div style={{ fontSize: 20, fontWeight: 600, lineHeight: '28px', fontVariantNumeric: 'tabular-nums' }}>
        {value}
      </div>
    </div>
  );
}

export default function MonitorWallPage(): ReactElement {
  const { token } = theme.useToken();
  const screens = Grid.useBreakpoint();
  const hasWideLayout = Boolean(screens.xl);
  const params = useParams<{ id?: string }>();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const id = params.id ?? '';

  const [overviews, setOverviews] = useState<RoomOverview[]>();
  const [overviewLoading, setOverviewLoading] = useState(true);
  const [overviewError, setOverviewError] = useState<string>();
  const [overviewUpdatedAt, setOverviewUpdatedAt] = useState<Date>();
  const [filter, setFilter] = useState<StatusFilter>('all');
  const [query, setQuery] = useState('');
  const [siderCollapsed, setSiderCollapsed] = useState(false);

  const [detailState, setDetail] = useState<DetailData>();
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState<string>();
  const [historyOpen, setHistoryOpen] = useState(false);
  const [recordingReplayRefreshToken, setRecordingReplayRefreshToken] = useState(0);
  const hostLiveDisabledRef = useRef(false);
  const detailRequestRef = useRef(0);

  const [streamUrl, setStreamUrl] = useState<string>();
  const [streamLoading, setStreamLoading] = useState(false);
  const [streamError, setStreamError] = useState<string>();
  const [streamAttempt, setStreamAttempt] = useState(0);
  const collapsed = siderCollapsed;

  const loadOverviews = useCallback(async (showIndicator = false): Promise<void> => {
    if (showIndicator) {
      setOverviewLoading(true);
    }
    try {
      const result = await fetchRoomOverviews();
      setOverviews(result);
      setOverviewError(undefined);
      setOverviewUpdatedAt(new Date());
    } catch (reason) {
      setOverviewError(getApiErrorMessage(reason, '无法加载直播间列表。'));
    } finally {
      if (showIndicator) {
        setOverviewLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    void loadOverviews(true);
    const timer = window.setInterval(() => {
      if (!document.hidden) {
        void loadOverviews(false);
      }
    }, 15_000);
    return () => window.clearInterval(timer);
  }, [loadOverviews]);

  useEffect(() => {
    if (id || !overviews || overviews.length === 0) {
      return;
    }
    const initial = overviews.find((item) => item.status?.live === true) ?? overviews[0];
    navigate(`/rooms/${initial.room.id}`, { replace: true });
  }, [id, overviews, navigate]);

  const loadDetail = useCallback(async (showSpinner = true): Promise<void> => {
    const request = ++detailRequestRef.current;
    if (!id) {
      setDetailLoading(false);
      return;
    }
    if (showSpinner) {
      setDetailLoading(true);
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
      let alertTotal = 0;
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
          alertTotal = alertResult.value.data.total;
        } else if (!isApiErrorCode(alertResult.reason, 'HOST_LIVE_DISABLED') && !hostLiveError) {
          hostLiveError = getApiErrorMessage(alertResult.reason, '无法加载主播在线检测告警。');
        }
      }

      if (request !== detailRequestRef.current) {
        return;
      }
      setDetail({
        room: roomResponse.data,
        status: statusResponse.data,
        sessions: sessionsResponse.data.items,
        snapshots: snapshotsResponse.data.items,
        runs: runsResponse.data.items,
        sessionTotal: sessionsResponse.data.total,
        snapshotTotal: snapshotsResponse.data.total,
        recordingTotal: runsResponse.data.total,
        hostLive,
        alerts,
        alertTotal,
        hostLiveDisabled,
        hostLiveError
      });
      setDetailError(undefined);
    } catch (reason) {
      if (request === detailRequestRef.current) {
        setDetailError(getApiErrorMessage(reason, '无法加载直播间详情。'));
      }
    } finally {
      if (request === detailRequestRef.current) {
        setDetailLoading(false);
      }
    }
  }, [id]);

  useEffect(() => {
    setDetail(undefined);
    setDetailError(undefined);
    setHistoryOpen(false);
    if (!id) {
      setDetailLoading(false);
      return;
    }
    void loadDetail(true);
    const timer = window.setInterval(() => {
      if (!document.hidden) {
        void loadDetail(false);
      }
    }, 15_000);
    return () => {
      window.clearInterval(timer);
      detailRequestRef.current += 1;
    };
  }, [id, loadDetail]);

  const detail = detailState?.room.id === id ? detailState : undefined;
  const liveRoomStatus = useCurrentRoomStatus(id);
  const currentStatus = liveRoomStatus.status ?? detail?.status;
  const isLive = currentStatus?.live === true;
  const liveTrackingEnabled = Boolean(id && isLive && detail && !detail.hostLiveDisabled);
  const liveTracking = useHostLiveTracking(id, liveTrackingEnabled);
  const trackedHostLive = liveTracking.status?.roomId === id ? liveTracking.status : undefined;
  const trackedFaceBoxes = trackedHostLive ? liveTracking.faceBoxes : [];
  const currentHostLive = trackedHostLive ?? detail?.hostLive;

  useEffect(() => {
    let cancelled = false;
    setStreamError(undefined);
    if (!id || !isLive) {
      setStreamUrl(undefined);
      setStreamLoading(false);
      return;
    }
    setStreamUrl(undefined);
    setStreamLoading(true);
    apiClient.monitoring
      .getRoomLiveStream({ id })
      .then((response) => {
        if (!cancelled) {
          setStreamUrl(response.data.url);
          setStreamLoading(false);
        }
      })
      .catch((reason: unknown) => {
        if (!cancelled) {
          setStreamError(
            isApiErrorCode(reason, 'LIVE_STREAM_UNAVAILABLE')
              ? '直播间可能刚开播或刚下播，暂时拿不到可播放的直播流。'
              : getApiErrorMessage(reason, '直播画面暂时不可用，请稍后重试。')
          );
          setStreamLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [id, isLive, streamAttempt]);

  const counts = useMemo(() => {
    const items = overviews ?? [];
    return {
      total: items.length,
      live: items.filter((item) => roomState(item) === 'live').length,
      offline: items.filter((item) => roomState(item) === 'offline').length,
      unknown: items.filter((item) => roomState(item) === 'unknown').length
    };
  }, [overviews]);

  const filterCounts = useMemo<Record<StatusFilter, number>>(
    () => ({
      all: counts.total,
      live: counts.live,
      offline: counts.offline,
      unknown: counts.unknown
    }),
    [counts]
  );

  const orderedRooms = useMemo(
    () =>
      [...(overviews ?? [])].sort(
        (left, right) =>
          Number(right.status?.live === true) - Number(left.status?.live === true) ||
          (right.status?.viewerCount ?? -1) - (left.status?.viewerCount ?? -1)
      ),
    [overviews]
  );

  const visibleRooms = useMemo(() => {
    const keyword = query.trim().toLowerCase();
    return orderedRooms
      .filter((item) => filter === 'all' || roomState(item) === filter)
      .filter((item) => {
        if (!keyword) {
          return true;
        }
        return [item.room.displayName, item.room.platformRoomId].some((value) =>
          value?.toLowerCase().includes(keyword)
        );
      });
  }, [filter, orderedRooms, query]);

  const activeOverview = overviews?.find((item) => item.room.id === id);
  const room = detail?.room ?? activeOverview?.room;
  const currentState: RoomState =
    currentStatus?.live === true
      ? 'live'
      : currentStatus?.live === false
        ? 'offline'
        : activeOverview?.status?.live === true
          ? 'live'
          : activeOverview?.status?.live === false
            ? 'offline'
            : 'unknown';

  useEffect(() => {
    const status = liveRoomStatus.status;
    if (!status) {
      return;
    }
    setOverviews((previous) => {
      if (!previous) {
        return previous;
      }
      let changed = false;
      const next = previous.map((item) => {
        if (item.room.id !== status.roomId) {
          return item;
        }
        const existing = item.status;
        if (
          existing &&
          existing.live === status.live &&
          existing.liveStartedAt === status.liveStartedAt &&
          existing.viewerCount === status.viewerCount &&
          existing.capturedAt === status.capturedAt &&
          existing.liveSessionId === status.liveSessionId
        ) {
          return item;
        }
        changed = true;
        return { ...item, status };
      });
      return changed ? next : previous;
    });
  }, [liveRoomStatus.status]);

  const refreshCurrent = (): void => {
    void loadOverviews(true);
    if (id) {
      void loadDetail(true);
      setRecordingReplayRefreshToken((value) => value + 1);
    }
  };

  const tabLabel = (label: string, count: number, active: boolean): ReactNode => (
    <span style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2, whiteSpace: 'nowrap' }}>
      <span style={{ fontSize: 12, fontWeight: active ? 600 : 400, lineHeight: '18px' }}>{label}</span>
      <span
        style={{
          minWidth: 20,
          padding: '0 5px',
          borderRadius: token.borderRadiusSM,
          background: active ? token.colorPrimaryBg : token.colorFillTertiary,
          color: active ? token.colorPrimary : token.colorTextTertiary,
          fontSize: 11,
          lineHeight: '16px',
          textAlign: 'center'
        }}
      >
        {count}
      </span>
    </span>
  );

  let stageContent: ReactNode;
  if (!detail) {
    stageContent = null;
  } else if (!isLive) {
    stageContent = (
      <Flex
        vertical
        align="center"
        justify="center"
        gap={8}
        style={{ height: '100%', padding: 24, textAlign: 'center' }}
      >
        <VideoCameraOutlined
          style={{ fontSize: 48, color: token.colorTextLightSolid, opacity: 0.45 }}
        />
        <Typography.Title level={4} style={{ margin: 0, color: token.colorTextLightSolid }}>
          当前未直播
        </Typography.Title>
        <Typography.Text style={{ color: token.colorTextLightSolid, opacity: 0.65 }}>
          开播后这里会自动显示直播画面
        </Typography.Text>
      </Flex>
    );
  } else if (streamLoading) {
    stageContent = (
      <Flex vertical align="center" justify="center" gap={12} style={{ height: '100%' }}>
        <Spin size="large" />
        <Typography.Text style={{ color: token.colorTextLightSolid }}>
          正在获取直播画面…
        </Typography.Text>
      </Flex>
    );
  } else if (streamError) {
    stageContent = (
      <Flex vertical align="center" justify="center" gap={12} style={{ height: '100%', padding: 24 }}>
        <Typography.Text style={{ color: token.colorTextLightSolid }}>
          直播画面暂不可用
        </Typography.Text>
        <Typography.Text style={{ color: token.colorTextLightSolid, opacity: 0.65 }}>
          {streamError}
        </Typography.Text>
        <Button onClick={() => setStreamAttempt((value) => value + 1)}>重新获取直播流</Button>
      </Flex>
    );
  } else if (streamUrl) {
    stageContent = (
      <LivePlayer
        key={streamUrl}
        url={streamUrl}
        label={`${roomName(detail.room)} 直播画面`}
        faceBoxes={trackedFaceBoxes}
        onRetry={() => setStreamAttempt((value) => value + 1)}
      />
    );
  } else {
    stageContent = (
      <Flex vertical align="center" justify="center" gap={12} style={{ height: '100%' }}>
        <Typography.Text style={{ color: token.colorTextLightSolid }}>
          正在等待直播流…
        </Typography.Text>
      </Flex>
    );
  }

  useErrorNotification({
    key: 'visual-overview-error',
    title: '列表刷新失败',
    error: overviewError,
    onRetry: () => void loadOverviews(true)
  });
  useErrorNotification({
    key: 'visual-detail-error',
    title: '直播间信息加载失败',
    error: detailError,
    onRetry: () => void loadDetail(true)
  });
  useErrorNotification({
    key: 'visual-host-live-error',
    title: '主播在线检测暂不可用',
    error: detail?.hostLiveError,
    onRetry: () => void loadDetail(true),
    type: 'warning'
  });

  const sidebarContent = (
    <div
      aria-label="直播间导航"
      style={
        {
          display: 'flex',
          flexDirection: 'column',
          minHeight: 0,
          height: '100%',
          padding: collapsed ? '4px 0 16px' : '12px 0 16px',
          '--visual-room-link-hover': token.colorFillTertiary
        } as CSSProperties
      }
    >
        {collapsed && (
          <Flex
            vertical
            align="center"
            gap={8}
            style={{ flex: 1, minHeight: 0, overflowY: 'auto' }}
          >
            <Tooltip
              title={`筛选直播间：${FILTER_LABEL[filter]}（${filterCounts[filter]}）`}
              placement="right"
            >
              <Dropdown
                trigger={['click']}
                placement="rightTop"
                menu={{
                  selectable: true,
                  selectedKeys: [filter],
                  onClick: ({ key }) => setFilter(key as StatusFilter),
                  items: FILTER_KEYS.map((key) => ({
                    key,
                    icon: filter === key ? <CheckOutlined /> : undefined,
                    label: (
                      <Flex justify="space-between" align="center" gap={16}>
                        <span>{FILTER_LABEL[key]}</span>
                        <span style={{ color: token.colorTextTertiary, fontSize: 12 }}>
                          {filterCounts[key]}
                        </span>
                      </Flex>
                    )
                  }))
                }}
              >
                <Button
                  type="text"
                  className="visual-room-link"
                  aria-label={`筛选直播间：${FILTER_LABEL[filter]}，${filterCounts[filter]} 个`}
                  style={{
                    display: 'grid',
                    width: 40,
                    height: 40,
                    padding: 0,
                    placeItems: 'center',
                    borderRadius: token.borderRadiusLG,
                    background: filter === 'all' ? undefined : token.colorPrimaryBg,
                    color: filter === 'all' ? token.colorText : token.colorPrimary
                  }}
                >
                  <FilterOutlined style={{ fontSize: 16 }} />
                </Button>
              </Dropdown>
            </Tooltip>
            {visibleRooms.length === 0 ? (
              <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                无
              </Typography.Text>
            ) : (
              visibleRooms.map((item) => {
                const state = roomState(item);
                const active = item.room.id === id;
                return (
                  <Tooltip
                    key={item.room.id}
                    title={`${roomName(item.room)} · ${STATE_LABEL[state]}`}
                    placement="right"
                  >
                    <Link
                      className="visual-room-link"
                      to={`/rooms/${item.room.id}`}
                      aria-label={`${roomName(item.room)} · ${STATE_LABEL[state]}`}
                      aria-current={active ? 'page' : undefined}
                      onClick={() => setHistoryOpen(false)}
                      style={{
                        display: 'grid',
                        width: 40,
                        height: 40,
                        placeItems: 'center',
                        borderRadius: token.borderRadiusLG,
                        background: active ? token.colorFillTertiary : undefined,
                        color: token.colorText
                      }}
                    >
                      <VideoCameraOutlined style={{ fontSize: 16 }} />
                    </Link>
                  </Tooltip>
                );
              })
            )}
          </Flex>
        )}
        <div
          style={{
            display: collapsed ? 'none' : 'flex',
            flexDirection: 'column',
            flex: 1,
            minHeight: 0
          }}
        >
        <Tabs
          className="visual-status-tabs"
          size="small"
          activeKey={filter}
          onChange={(key) => setFilter(key as StatusFilter)}
          tabBarGutter={0}
          tabBarStyle={{ marginBottom: 12 }}
          items={[
            { key: 'all', label: tabLabel('全部', counts.total, filter === 'all') },
            { key: 'live', label: tabLabel('直播中', counts.live, filter === 'live') },
            { key: 'offline', label: tabLabel('未直播', counts.offline, filter === 'offline') },
            { key: 'unknown', label: tabLabel('暂无观测', counts.unknown, filter === 'unknown') }
          ]}
        />
        <Input
          allowClear
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          prefix={<SearchOutlined />}
          placeholder="搜索直播间名称或编号"
          aria-label="搜索直播间"
          style={{ marginBottom: 12 }}
        />
        <div style={{ minHeight: 0, overflowY: 'auto', flex: 1 }}>
          {overviewLoading && overviews === undefined ? (
            <Skeleton active paragraph={{ rows: 5 }} />
          ) : visibleRooms.length === 0 ? (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description={(overviews?.length ?? 0) === 0 ? '还没有直播间' : '没有符合条件的直播间'}
            />
          ) : (
            <List
              split={false}
              dataSource={visibleRooms}
              renderItem={(item) => {
                const state = roomState(item);
                const active = item.room.id === id;
                return (
                  <List.Item style={{ padding: 0, marginBottom: 4 }}>
                    <Link
                      className="visual-room-link"
                      to={`/rooms/${item.room.id}`}
                      aria-current={active ? 'page' : undefined}
                      onClick={() => setHistoryOpen(false)}
                      style={{
                        display: 'block',
                        width: '100%',
                        padding: '8px 10px',
                        borderRadius: token.borderRadiusLG,
                        background: active ? token.colorFillTertiary : undefined,
                        textDecoration: 'none',
                        color: 'inherit'
                      }}
                    >
                      <Flex gap={10} align="flex-start">
                        <VideoCameraOutlined
                          style={{ flex: 'none', marginTop: 3, color: token.colorTextSecondary, fontSize: 16 }}
                        />
                        <div style={{ flex: 1, minWidth: 0 }}>
                          <Flex justify="space-between" align="center" gap={8}>
                            <Typography.Text strong ellipsis style={{ fontSize: 14 }}>
                              {roomName(item.room)}
                            </Typography.Text>
                            <Tag color={stateTagColor(state)} style={{ marginInlineEnd: 0 }}>
                              {STATE_LABEL[state]}
                            </Tag>
                          </Flex>
                          <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                            抖音 · {item.room.platformRoomId}
                          </Typography.Text>
                          <Flex gap={8} align="center" style={{ marginTop: 6, fontSize: 12 }}>
                            {state === 'live' ? (
                              <>
                                <Typography.Text type="secondary">
                                  <EyeOutlined /> {formatViewerCount(item.status?.viewerCount)}
                                </Typography.Text>
                                <Typography.Text type="secondary">
                                  <ClockCircleOutlined /> {formatLiveDuration(item.status?.liveStartedAt)}
                                </Typography.Text>
                              </>
                            ) : (
                              <Typography.Text type="secondary">
                                最近观测 {formatRelativeTime(item.status?.capturedAt)}
                              </Typography.Text>
                            )}
                          </Flex>
                        </div>
                      </Flex>
                    </Link>
                  </List.Item>
                );
              }}
            />
          )}
        </div>
        <Typography.Text type="secondary" style={{ fontSize: 12, marginTop: 8 }}>
          {overviewUpdatedAt ? `列表更新于 ${overviewUpdatedAt.toLocaleTimeString('zh-CN', { hour12: false })}` : '正在加载…'}
        </Typography.Text>
        </div>
    </div>
  );

  return (
    <ProLayout
      layout="mix"
      navTheme="light"
      title="Insight 直播监控"
      logo={
        <span
          aria-hidden
          style={{
            display: 'grid',
            width: 32,
            height: 32,
            placeItems: 'center',
            borderRadius: 9,
            background: token.colorPrimary,
            color: token.colorTextLightSolid,
            fontSize: 17
          }}
        >
          <RadarChartOutlined />
        </span>
      }
      fixSiderbar
      fixedHeader
      siderWidth={216}
      location={{ pathname }}
      route={{ routes: [] }}
      collapsed={siderCollapsed}
      onCollapse={(nextCollapsed) => setSiderCollapsed(nextCollapsed)}
      onMenuHeaderClick={() => navigate('/')}
      avatarProps={{ render: () => <UserMenu /> }}
      contentStyle={{ padding: 0, background: token.colorBgLayout }}
      menuContentRender={() => sidebarContent}
    >
      <div
        style={
          hasWideLayout
            ? {
                minWidth: 0,
                padding: '20px 24px 20px',
                height: 'calc(100vh - 56px)',
                display: 'flex',
                flexDirection: 'column',
                overflow: 'hidden'
              }
            : { minWidth: 0, padding: '20px 24px 32px' }
        }
      >
        {room ? (
          <>
            <Flex justify="space-between" align="center" gap={16} wrap style={{ marginBottom: 16, flex: '0 0 auto' }}>
              <div style={{ minWidth: 0 }}>
                <Typography.Title level={4} style={{ margin: 0 }}>
                  {roomName(room)}
                </Typography.Title>
                <Space size={8} wrap style={{ marginTop: 8 }}>
                  <Tag color={stateTagColor(currentState)}>{STATE_LABEL[currentState]}</Tag>
                  <Typography.Text type="secondary">抖音 · 房间 {room.platformRoomId}</Typography.Text>
                </Space>
              </div>
              <Space wrap>
                <Button icon={<ReloadOutlined />} loading={detailLoading || overviewLoading} onClick={refreshCurrent}>
                  刷新
                </Button>
                <Button icon={<HistoryOutlined />} disabled={!detail} onClick={() => setHistoryOpen(true)}>
                  历史记录
                </Button>
                <Button icon={<LinkOutlined />} disabled={!room.roomUrl} href={room.roomUrl ?? undefined} target="_blank" rel="noreferrer">
                  直播间链接
                </Button>
              </Space>
            </Flex>
            {detail ? (
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: hasWideLayout ? 'auto minmax(0, 1fr)' : 'minmax(0, 1fr)',
                  gridTemplateRows: hasWideLayout ? 'minmax(0, 1fr)' : undefined,
                  gap: hasWideLayout ? 24 : 16,
                  alignItems: hasWideLayout ? 'stretch' : 'start',
                  flex: hasWideLayout ? 1 : undefined,
                  minHeight: hasWideLayout ? 0 : undefined
                }}
              >
                <div
                  className="visual-live-stage"
                  style={{
                    minWidth: 0,
                    width: hasWideLayout ? undefined : 'min(100%, 420px)',
                    height: hasWideLayout ? '100%' : undefined,
                    aspectRatio: '9 / 16',
                    flex: '0 0 auto'
                  }}
                >
                  <Card
                    style={{
                      overflow: 'hidden',
                      height: hasWideLayout ? '100%' : undefined
                    }}
                    styles={{
                      body: {
                        padding: 0,
                        height: hasWideLayout ? '100%' : undefined
                      }
                    }}
                  >
                    <div
                      style={{
                        position: 'relative',
                        width: '100%',
                        height: hasWideLayout ? '100%' : undefined,
                        aspectRatio: '9 / 16',
                        background: token.colorBgSpotlight,
                        overflow: 'hidden'
                      }}
                    >
                      {stageContent}
                      <Flex
                        justify="space-between"
                        align="center"
                        style={{
                          position: 'absolute',
                          inset: '0 0 auto 0',
                          zIndex: 1,
                          padding: '12px 16px',
                          background:
                            'linear-gradient(180deg, rgba(0, 0, 0, 0.5) 0%, rgba(0, 0, 0, 0) 100%)',
                          color: token.colorTextLightSolid,
                          pointerEvents: 'none'
                        }}
                      >
                        <Flex gap={8} align="center">
                          <VideoCameraOutlined style={{ color: token.colorTextLightSolid }} />
                          <Typography.Text strong style={{ color: token.colorTextLightSolid }}>
                            直播画面
                          </Typography.Text>
                        </Flex>
                      </Flex>
                    </div>
                  </Card>
                </div>
                <div
                  className="visual-live-details"
                  style={{
                    minWidth: 0,
                    minHeight: 0,
                    overflowY: hasWideLayout ? 'auto' : undefined,
                    overscrollBehavior: 'contain',
                    paddingRight: hasWideLayout ? 4 : undefined,
                    paddingBottom: hasWideLayout ? 8 : undefined,
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 12
                  }}
                >
                  <Card
                    size="small"
                    title="直播间详情"
                    extra={
                      <Button type="link" size="small" onClick={() => setHistoryOpen(true)}>
                        查看详情
                      </Button>
                    }
                    styles={{ body: { padding: '14px 20px 16px' } }}
                    style={{ width: '100%' }}
                  >
                    <Flex justify="space-between" align="center" gap={16} wrap>
                      <Flex align="center" gap={12} wrap>
                        <Tag
                          color={stateTagColor(currentState)}
                          style={{ marginInlineEnd: 0, fontSize: 14, lineHeight: '22px', paddingInline: 10 }}
                        >
                          {STATE_LABEL[currentState]}
                        </Tag>
                        <Flex align="center" gap={6}>
                          <Typography.Text style={{ fontSize: 15, fontWeight: 500 }}>
                            {detail.room.platform === 'douyin' ? '抖音' : detail.room.platform}
                          </Typography.Text>
                          <Typography.Text type="secondary">·</Typography.Text>
                          <Typography.Text type="secondary">房间</Typography.Text>
                          <Typography.Text copyable style={{ fontSize: 15 }}>
                            {detail.room.platformRoomId}
                          </Typography.Text>
                        </Flex>
                        {detail.room.enabled ? (
                          <Badge status="success" text="监控已开启" />
                        ) : (
                          <Badge status="default" text="监控已停用" />
                        )}
                      </Flex>
                      <Flex align="center" gap={8} wrap>
                        <Typography.Text type="secondary">主播在线检测</Typography.Text>
                        {detail.hostLiveDisabled ? (
                          <Tooltip title="开启 realtime 后，OpenCV 会在检测到人脸框时显示主播在席。">
                            <Typography.Text type="secondary">未启用</Typography.Text>
                          </Tooltip>
                        ) : currentHostLive ? (
                          <>
                            <Badge
                              status={
                                currentHostLive.state === 'host_present'
                                  ? 'success'
                                  : currentHostLive.state === 'host_absent'
                                    ? 'default'
                                    : 'warning'
                              }
                              text={
                                HOST_STATE_LABEL[currentHostLive.state ?? 'unknown'] ??
                                currentHostLive.state ??
                                '状态未知'
                              }
                            />
                            <Typography.Text type="secondary">
                              人脸框 {currentHostLive.lastMatchedFaces ?? 0}
                            </Typography.Text>
                          </>
                        ) : (
                          <Typography.Text type="secondary">暂无结果</Typography.Text>
                        )}
                      </Flex>
                    </Flex>
                    <div style={{ height: 1, background: token.colorBorderSecondary, margin: '14px 0' }} />
                    <Flex justify="space-between" align="center" gap={24} wrap>
                      <Flex align="center" gap={36} wrap>
                        <SummaryMetric
                          label="观众数"
                          value={formatViewerCount(currentStatus?.viewerCount)}
                        />
                        <SummaryMetric
                          label="已开播"
                          value={
                            currentStatus?.liveStartedAt
                              ? formatLiveClock(currentStatus.liveStartedAt, liveRoomStatus.now)
                              : '—'
                          }
                        />
                      </Flex>
                      <Flex align="center" gap={20} wrap>
                        <Typography.Text type="secondary">直播记录</Typography.Text>
                        <Flex align="baseline" gap={6}>
                          <Typography.Text type="secondary" style={{ fontSize: 12 }}>开播</Typography.Text>
                          <Typography.Text style={{ fontSize: 18, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
                            {detail.sessionTotal}
                          </Typography.Text>
                        </Flex>
                        <Flex align="baseline" gap={6}>
                          <Typography.Text type="secondary" style={{ fontSize: 12 }}>快照</Typography.Text>
                          <Typography.Text style={{ fontSize: 18, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
                            {detail.snapshotTotal}
                          </Typography.Text>
                        </Flex>
                        <Flex align="baseline" gap={6}>
                          <Typography.Text type="secondary" style={{ fontSize: 12 }}>录制</Typography.Text>
                          <Typography.Text style={{ fontSize: 18, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
                            {detail.recordingTotal}
                          </Typography.Text>
                        </Flex>
                      </Flex>
                    </Flex>
                  </Card>
                  <RecordingReplay
                    roomId={detail.room.id}
                    refreshToken={recordingReplayRefreshToken}
                    fillHeight={hasWideLayout}
                  />
                </div>
              </div>
            ) : detailError ? (
              <Card>
                <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="直播画面暂不可用" />
              </Card>
            ) : (
              <Card><Skeleton active paragraph={{ rows: 8 }} /></Card>
            )}
          </>
        ) : overviews === undefined || overviewLoading ? (
          <Card><Skeleton active paragraph={{ rows: 8 }} /></Card>
        ) : overviews.length === 0 ? (
          <Card>
            <Empty description="还没有直播间，请先到管理后台添加直播间。" />
          </Card>
        ) : (
          <Card><Skeleton active paragraph={{ rows: 8 }} /></Card>
        )}
      </div>

      <Drawer
        title={detail ? `直播记录 · ${roomName(detail.room)}` : '直播记录'}
        width="min(760px, 92vw)"
        open={historyOpen}
        onClose={() => setHistoryOpen(false)}
        destroyOnHidden
      >
        {detail ? (
          <Tabs
            items={[
              {
                key: 'sessions',
                label: `开播记录（${detail.sessionTotal}）`,
                children: (
                  <Table<LiveSessionResponse>
                    rowKey="id"
                    size="small"
                    pagination={false}
                    dataSource={detail.sessions}
                    locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无开播记录" /> }}
                    scroll={{ x: 760 }}
                    columns={[
                      { title: '开播时间', dataIndex: 'startedAt', render: (value: string) => formatDateTime(value) },
                      { title: '最后观测在线', dataIndex: 'lastSeenLiveAt', render: (value: string) => formatDateTime(value) },
                      {
                        title: '结束时间',
                        dataIndex: 'endedAt',
                        render: (value: string | null | undefined) =>
                          value ? formatDateTime(value) : <Tag color="processing">进行中</Tag>
                      },
                      { title: '场次 ID', dataIndex: 'id', ellipsis: true }
                    ]}
                  />
                )
              },
              {
                key: 'snapshots',
                label: `状态快照（${detail.snapshotTotal}）`,
                children: (
                  <Table<RoomSnapshotResponse>
                    rowKey="id"
                    size="small"
                    pagination={false}
                    dataSource={detail.snapshots}
                    locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无状态快照" /> }}
                    scroll={{ x: 700 }}
                    columns={[
                      { title: '观测时间', dataIndex: 'capturedAt', render: (value: string) => formatDateTime(value) },
                      {
                        title: '状态',
                        dataIndex: 'status',
                        render: (value: string) => value === 'live' ? <Tag color="success">直播中</Tag> : <Tag>未直播</Tag>
                      },
                      {
                        title: '观众数',
                        dataIndex: 'viewerCount',
                        render: (value: number | null | undefined) => formatViewerCount(value)
                      },
                      { title: '直播场次', dataIndex: 'liveSessionId', ellipsis: true, render: (value: string | null | undefined) => value ?? '—' }
                    ]}
                  />
                )
              },
              {
                key: 'recordings',
                label: `录制记录（${detail.recordingTotal}）`,
                children: (
                  <Table<RecordingRunResponse>
                    rowKey="id"
                    size="small"
                    pagination={false}
                    dataSource={detail.runs}
                    locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无录制记录" /> }}
                    scroll={{ x: 800 }}
                    columns={[
                      { title: '开始时间', dataIndex: 'startedAt', render: (value: string) => formatDateTime(value) },
                      {
                        title: '结束时间',
                        dataIndex: 'endedAt',
                        render: (value: string | null | undefined) => value ? formatDateTime(value) : '—'
                      },
                      {
                        title: '状态',
                        dataIndex: 'status',
                        render: (value: string) => <Tag color={RUN_STATUS_COLOR[value] ?? 'default'}>{RUN_STATUS_LABEL[value] ?? value}</Tag>
                      },
                      { title: '退出码', dataIndex: 'exitCode', render: (value: number | null | undefined) => value ?? '—' },
                      { title: '失败原因', dataIndex: 'failure', render: (value: string | null | undefined) => value ?? '—' }
                    ]}
                  />
                )
              },
              {
                key: 'alerts',
                label: `主播告警（${detail.alertTotal}）`,
                children: detail.hostLiveDisabled ? (
                  <Alert type="info" showIcon title="主播在线检测未启用" description="暂无主播在席告警。" />
                ) : (
                  <Table<HostLiveAlertResponse>
                    rowKey="id"
                    size="small"
                    pagination={false}
                    dataSource={detail.alerts}
                    locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无告警记录" /> }}
                    scroll={{ x: 720 }}
                    columns={[
                      { title: '时间', dataIndex: 'occurredAt', render: (value: string) => formatDateTime(value) },
                      { title: '类型', dataIndex: 'kind', render: (value: string) => ALERT_LABEL[value] ?? value },
                      { title: '原因', dataIndex: 'reason' },
                      {
                        title: '通知',
                        key: 'notification',
                        render: (_: unknown, alert: HostLiveAlertResponse) => {
                          if (alert.notifiedAt) {
                            return <Tag color="success">已通知</Tag>;
                          }
                          if (alert.notificationAttempts > 0) {
                            return <Tag color="warning">已尝试 {alert.notificationAttempts} 次</Tag>;
                          }
                          return <Tag>无需通知</Tag>;
                        }
                      }
                    ]}
                  />
                )
              }
            ]}
          />
        ) : (
          <Spin />
        )}
      </Drawer>
    </ProLayout>
  );
}
