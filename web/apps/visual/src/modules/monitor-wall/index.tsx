import { ClockCircleOutlined, EyeOutlined, ReloadOutlined, SearchOutlined } from '@ant-design/icons';
import {
  fetchRoomOverviews,
  formatDateTime,
  formatLiveDuration,
  formatRelativeTime,
  formatViewerCount,
  getApiErrorMessage
} from '@insight/site-utils';
import type { RoomOverview } from '@insight/site-utils';
import { Alert, Badge, Button, Card, Empty, Input, Segmented, Skeleton, Tag, Tooltip, Typography, theme } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useMemo, useState } from 'react';
import type { ReactElement, ReactNode } from 'react';

type StatusFilter = 'all' | 'live' | 'offline' | 'unknown';

interface MetricProps {
  label: string;
  value: ReactNode;
  tone?: string;
}

function Metric({ label, value, tone }: MetricProps): ReactElement {
  const { token } = theme.useToken();
  return (
    <div
      style={{
        minWidth: 116,
        padding: '16px 18px',
        border: `1px solid ${token.colorBorderSecondary}`,
        borderRadius: token.borderRadiusLG,
        background: token.colorBgContainer
      }}
    >
      <div style={{ color: token.colorTextSecondary, fontSize: 12, marginBottom: 6 }}>{label}</div>
      <div style={{ color: tone ?? token.colorText, fontSize: 30, fontWeight: 650, lineHeight: 1.1 }}>
        {value}
      </div>
    </div>
  );
}

function roomName(item: RoomOverview): string {
  return item.room.displayName?.trim() || item.room.platformRoomId;
}

function roomState(item: RoomOverview): 'live' | 'offline' | 'unknown' {
  if (item.status?.live === true) return 'live';
  if (item.status?.live === false) return 'offline';
  return 'unknown';
}

function stateLabel(item: RoomOverview): string {
  const state = roomState(item);
  return state === 'live' ? '直播中' : state === 'offline' ? '未开播' : '暂无观测';
}

function hostStateLabel(item: RoomOverview): string {
  const state = item.hostLive?.state;
  return state === 'host_present' ? '主播在席' : state === 'host_absent' ? '主播不在席' : '主播状态未知';
}

export default function MonitorWallPage(): ReactElement {
  const { token } = theme.useToken();
  const [overviews, setOverviews] = useState<RoomOverview[]>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [filter, setFilter] = useState<StatusFilter>('all');
  const [query, setQuery] = useState('');
  const [updatedAt, setUpdatedAt] = useState<Date>();

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    if (showSpinner) {
      setLoading(true);
    }
    try {
      const result = await fetchRoomOverviews();
      setOverviews(result);
      setError(undefined);
      setUpdatedAt(new Date());
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法加载直播监控数据。'));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => {
      if (!document.hidden) {
        void load(false);
      }
    }, 15_000);
    return () => window.clearInterval(timer);
  }, [load]);

  const visibleRooms = useMemo(() => {
    const keyword = query.trim().toLowerCase();
    return [...(overviews ?? [])]
      .filter((item) => filter === 'all' || roomState(item) === filter)
      .filter((item) => {
        if (!keyword) return true;
        return [item.room.displayName, item.room.platformRoomId].some((value) =>
          value?.toLowerCase().includes(keyword)
        );
      })
      .sort(
        (left, right) =>
          Number(right.status?.live === true) - Number(left.status?.live === true) ||
          (right.status?.viewerCount ?? -1) - (left.status?.viewerCount ?? -1)
      );
  }, [filter, overviews, query]);

  const counts = useMemo(() => {
    const items = overviews ?? [];
    return {
      total: items.length,
      live: items.filter((item) => roomState(item) === 'live').length,
      offline: items.filter((item) => roomState(item) === 'offline').length,
      unknown: items.filter((item) => roomState(item) === 'unknown').length,
      hostPresent: items.filter((item) => item.hostLive?.state === 'host_present').length
    };
  }, [overviews]);

  const isInitialLoading = loading && overviews === undefined;

  return (
    <main>
      <header
        style={{
          display: 'flex',
          alignItems: 'flex-end',
          justifyContent: 'space-between',
          gap: 16,
          flexWrap: 'wrap',
          marginBottom: 24
        }}
      >
        <div>
          <Typography.Text style={{ color: token.colorPrimary, letterSpacing: '0.14em', fontSize: 12 }}>
            LIVE MONITOR
          </Typography.Text>
          <Typography.Title level={1} style={{ margin: '4px 0 6px', fontSize: 'clamp(28px, 4vw, 42px)' }}>
            直播监控墙
          </Typography.Title>
          <Typography.Paragraph type="secondary" style={{ marginBottom: 0 }}>
            每 15 秒自动刷新直播状态、观众数与主播在席情况。
          </Typography.Paragraph>
        </div>
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          立即刷新
        </Button>
      </header>

      {error && (
        <Alert
          showIcon
          type="error"
          title="监控数据加载失败"
          description={error}
          style={{ marginBottom: 16 }}
          action={<Button size="small" onClick={() => void load()}>重试</Button>}
        />
      )}

      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, marginBottom: 20 }}>
        <Metric label="直播间总数" value={counts.total} />
        <Metric label="正在直播" value={counts.live} tone={token.colorSuccess} />
        <Metric label="主播在席" value={counts.hostPresent} tone={token.colorPrimary} />
      </div>

      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
          flexWrap: 'wrap',
          marginBottom: 16
        }}
      >
        <Segmented<StatusFilter>
          value={filter}
          onChange={setFilter}
          options={[
            { label: `全部 ${counts.total}`, value: 'all' },
            { label: `直播中 ${counts.live}`, value: 'live' },
            { label: `未开播 ${counts.offline}`, value: 'offline' },
            { label: `暂无观测 ${counts.unknown}`, value: 'unknown' }
          ]}
        />
        <Input
          allowClear
          prefix={<SearchOutlined />}
          placeholder="搜索直播间名称或编号"
          style={{ width: 'min(280px, 100%)' }}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
      </div>

      {isInitialLoading ? (
        <div
          style={{
            display: 'grid',
            gap: 16,
            gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))'
          }}
        >
          {Array.from({ length: 6 }, (_, index) => (
            <Card key={index}><Skeleton active /></Card>
          ))}
        </div>
      ) : visibleRooms.length === 0 ? (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description={
            (overviews?.length ?? 0) === 0
              ? '还没有直播间，请先在管理后台添加直播间。'
              : '没有符合当前条件的直播间。'
          }
        />
      ) : (
        <div
          style={{
            display: 'grid',
            gap: 16,
            gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))'
          }}
        >
          {visibleRooms.map((item) => {
            const state = roomState(item);
            const badgeStatus = state === 'live' ? 'success' : state === 'unknown' ? 'warning' : 'default';
            const hostState = item.hostLive?.state;
            return (
              <Link
                key={item.room.id}
                to={`/rooms/${item.room.id}`}
                style={{ color: 'inherit', textDecoration: 'none' }}
              >
                <Card
                  hoverable
                  style={{ height: '100%', borderColor: state === 'live' ? token.colorSuccess : undefined }}
                >
                  <div style={{ display: 'flex', justifyContent: 'space-between', gap: 12 }}>
                    <div style={{ minWidth: 0 }}>
                      <Typography.Text strong ellipsis style={{ display: 'block', fontSize: 18 }}>
                        {roomName(item)}
                      </Typography.Text>
                      <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                        抖音 · {item.room.platformRoomId}
                      </Typography.Text>
                    </div>
                    <Badge status={badgeStatus} text={stateLabel(item)} />
                  </div>
                  <div style={{ display: 'flex', alignItems: 'baseline', gap: 8, marginTop: 24 }}>
                    <span style={{ fontSize: 34, fontWeight: 650, lineHeight: 1 }}>
                      {formatViewerCount(item.status?.viewerCount)}
                    </span>
                    <Typography.Text type="secondary">观众</Typography.Text>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      flexWrap: 'wrap',
                      gap: 8,
                      marginTop: 18
                    }}
                  >
                    {state === 'live' ? (
                      <Tag icon={<ClockCircleOutlined />} color="success">
                        已开播 {formatLiveDuration(item.status?.liveStartedAt)}
                      </Tag>
                    ) : (
                      <Tag color={hostState === 'host_present' ? 'success' : hostState === 'host_absent' ? 'default' : 'warning'}>
                        {hostStateLabel(item)}
                      </Tag>
                    )}
                    {state === 'live' && (
                      <Tag color={hostState === 'host_present' ? 'success' : hostState === 'host_absent' ? 'default' : 'warning'}>
                        {hostStateLabel(item)}
                      </Tag>
                    )}
                    <Tooltip title={formatDateTime(item.status?.capturedAt)}>
                      <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                        观测 {formatRelativeTime(item.status?.capturedAt)}
                      </Typography.Text>
                    </Tooltip>
                  </div>
                </Card>
              </Link>
            );
          })}
        </div>
      )}

      <Typography.Paragraph type="secondary" style={{ marginTop: 18, marginBottom: 0, fontSize: 12 }}>
        {updatedAt ? `最近更新 ${formatDateTime(updatedAt.toISOString())}` : '正在加载监控数据…'}
      </Typography.Paragraph>
    </main>
  );
}
