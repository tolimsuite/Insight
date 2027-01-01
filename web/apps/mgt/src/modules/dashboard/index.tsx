import { ReloadOutlined, VideoCameraOutlined } from '@ant-design/icons';
import {
  fetchRoomOverviews,
  formatRelativeTime,
  formatViewerCount,
  getApiErrorMessage
} from '@insight/site-utils';
import type { RoomOverview } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { Button, Card, Col, Empty, Row, Skeleton, Statistic, Tag, Typography, theme } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useMemo, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { EndpointSummaryCard } from './components/endpoint-summary-card';
import { SystemSummaryCard } from './components/system-summary-card';

function roomName(room: RoomOverview['room']): string {
  return room.displayName?.trim() || room.platformRoomId;
}

const liveRooms = (items: RoomOverview[]): RoomOverview[] =>
  items.filter((item) => item.status?.live === true);

export default function DashboardPage(): ReactElement {
  const { token } = theme.useToken();
  const [overviews, setOverviews] = useState<RoomOverview[]>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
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
      setError(getApiErrorMessage(reason, '无法加载直播间总览。'));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(false), 30_000);
    return () => window.clearInterval(timer);
  }, [load]);

  useErrorNotification({
    key: 'mgt-dashboard-error',
    title: '总览数据加载失败',
    error,
    onRetry: () => void load()
  });

  const counts = useMemo(() => {
    const items = overviews ?? [];
    return {
      total: items.length,
      enabled: items.filter((item) => item.room.enabled).length,
      live: liveRooms(items).length,
      hostPresent: items.filter((item) => item.hostLive?.state === 'host_present').length
    };
  }, [overviews]);

  const activeRooms = useMemo(
    () =>
      liveRooms(overviews ?? []).sort(
        (left, right) => (right.status?.viewerCount ?? 0) - (left.status?.viewerCount ?? 0)
      ),
    [overviews]
  );

  return (
    <PageContainer
      title="运行总览"
      subTitle="汇总所有直播间的当前状态"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      {overviews === undefined && loading ? (
        <Card>
          <Skeleton active paragraph={{ rows: 5 }} />
        </Card>
      ) : (
        <>
          <Row gutter={[16, 16]}>
            <Col xs={24} sm={12} xl={6}>
              <Card>
                <Statistic title="已纳管直播间" value={counts.total} suffix="个" />
              </Card>
            </Col>
            <Col xs={24} sm={12} xl={6}>
              <Card>
                <Statistic
                  title="直播中"
                  value={counts.live}
                  suffix="个"
                  styles={{ content: { color: counts.live > 0 ? token.colorSuccess : undefined } }}
                />
              </Card>
            </Col>
            <Col xs={24} sm={12} xl={6}>
              <Card>
                <Statistic title="已开启监控" value={counts.enabled} suffix="个" />
              </Card>
            </Col>
            <Col xs={24} sm={12} xl={6}>
              <Card>
                <Statistic title="主播在线" value={counts.hostPresent} suffix="个" />
              </Card>
            </Col>
          </Row>

          <Card
            title="正在直播"
            style={{ marginTop: 16 }}
            extra={<Link to="/rooms">管理直播间</Link>}
          >
            {activeRooms.length === 0 ? (
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description="当前没有正在直播的直播间"
              />
            ) : (
              <div>
                {activeRooms.map((item, index) => (
                  <div
                    key={item.room.id}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      flexWrap: 'wrap',
                      gap: 12,
                      padding: '12px 0',
                      borderBottom:
                        index === activeRooms.length - 1
                          ? undefined
                          : `1px solid ${token.colorBorderSecondary}`
                    }}
                  >
                    <VideoCameraOutlined style={{ color: token.colorSuccess, fontSize: 20 }} />
                    <div style={{ flex: '1 1 220px', minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                        <Link to={`/rooms/${item.room.id}`}>{roomName(item.room)}</Link>
                        <Tag color="success">直播中</Tag>
                      </div>
                      <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                        房间 {item.room.platformRoomId} · 最近观测 {formatRelativeTime(item.status?.capturedAt)}
                      </Typography.Text>
                    </div>
                    <Typography.Text strong style={{ whiteSpace: 'nowrap' }}>
                      观众 {formatViewerCount(item.status?.viewerCount)}
                    </Typography.Text>
                    <Link to={`/rooms/${item.room.id}`}>查看详情</Link>
                  </div>
                ))}
              </div>
            )}
          </Card>

          <EndpointSummaryCard />
          <SystemSummaryCard />

          <Typography.Paragraph type="secondary" style={{ marginTop: 16, marginBottom: 0 }}>
            {updatedAt ? `数据更新于 ${updatedAt.toLocaleTimeString('zh-CN', { hour12: false })}` : '数据加载中…'}
          </Typography.Paragraph>
        </>
      )}
    </PageContainer>
  );
}
