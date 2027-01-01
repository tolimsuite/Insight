import {
  HeartOutlined,
  InboxOutlined,
  NotificationOutlined,
  ReloadOutlined,
  SendOutlined
} from '@ant-design/icons';
import type {
  HealthResponse,
  InboxStatsResponse,
  NotificationStatsResponse,
  OutboxStatsResponse
} from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { Button, Card, Col, Row, Space, Statistic, Tag, Typography, theme } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { EndpointSummaryCard } from '@/modules/dashboard/components/endpoint-summary-card';
import { apiClient } from '@/requests';

function healthTag(health: HealthResponse | undefined, loading: boolean): ReactElement {
  if (loading && !health) {
    return <Tag>检测中</Tag>;
  }
  if (!health) {
    return <Tag>未知</Tag>;
  }
  if (health.status === 'ok') {
    return <Tag color="success">正常</Tag>;
  }
  return <Tag color="warning">{health.status}</Tag>;
}

export default function SystemHealthPage(): ReactElement {
  const { token } = theme.useToken();
  const [health, setHealth] = useState<HealthResponse>();
  const [notifications, setNotifications] = useState<NotificationStatsResponse>();
  const [outbox, setOutbox] = useState<OutboxStatsResponse>();
  const [inbox, setInbox] = useState<InboxStatsResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [updatedAt, setUpdatedAt] = useState<Date>();
  const [refreshKey, setRefreshKey] = useState(0);
  const seqRef = useRef(0);

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    const seq = ++seqRef.current;
    if (showSpinner) {
      setLoading(true);
    }
    const [healthResult, notificationsResult, outboxResult, inboxResult] = await Promise.allSettled([
      apiClient.system.health(),
      apiClient.notifications.getNotificationStats(),
      apiClient.operations.getOutboxOperations({ page: 1, size: 1 }),
      apiClient.operations.getInboxOperations({ page: 1, size: 1 })
    ]);
    if (seq !== seqRef.current) {
      return;
    }
    const errors: string[] = [];
    if (healthResult.status === 'fulfilled') {
      setHealth(healthResult.value.data);
    } else {
      errors.push(`API 健康检查：${getApiErrorMessage(healthResult.reason)}`);
    }
    if (notificationsResult.status === 'fulfilled') {
      setNotifications(notificationsResult.value.data);
    } else {
      errors.push(`通知统计：${getApiErrorMessage(notificationsResult.reason)}`);
    }
    if (outboxResult.status === 'fulfilled') {
      setOutbox(outboxResult.value.data.counts);
    } else {
      errors.push(`Outbox：${getApiErrorMessage(outboxResult.reason)}`);
    }
    if (inboxResult.status === 'fulfilled') {
      setInbox(inboxResult.value.data.counts);
    } else {
      errors.push(`Inbox：${getApiErrorMessage(inboxResult.reason)}`);
    }
    setError(errors.length > 0 ? errors.join('；') : undefined);
    setUpdatedAt(new Date());
    setLoading(false);
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-system-health-error',
    title: '系统健康数据加载失败',
    error,
    onRetry: () => void load(),
    type: 'warning'
  });

  const handleRefresh = (): void => {
    setRefreshKey((value) => value + 1);
    void load();
  };

  return (
    <PageContainer
      title="系统健康"
      subTitle="检查服务可用性、通知投递与事件队列状态"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={handleRefresh}>
          刷新
        </Button>
      }
    >
      <Row gutter={[16, 16]}>
        <Col xs={24} sm={12} xl={6}>
          <Card
            title={
              <Space size={8}>
                <HeartOutlined />
                API 服务
              </Space>
            }
            extra={healthTag(health, loading)}
            loading={loading && !health}
          >
            <Typography.Paragraph type="secondary" style={{ marginBottom: 8 }}>
              HTTP 进程存活检查
            </Typography.Paragraph>
            <Typography.Text>
              健康状态：{health ? health.status : '—'}
            </Typography.Text>
          </Card>
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Card
            title={
              <Space size={8}>
                <NotificationOutlined />
                通知投递
              </Space>
            }
            extra={<Link to="/notifications/channels">通知中心</Link>}
            loading={loading && !notifications}
          >
            <Statistic
              title="已成功投递"
              value={notifications?.delivered ?? '—'}
              suffix="次"
              styles={{
                content: {
                  color:
                    notifications && notifications.delivered > 0
                      ? token.colorSuccess
                      : undefined
                }
              }}
            />
            <Typography.Text type="secondary" style={{ display: 'block', marginTop: 8, fontSize: 12 }}>
              入队 {notifications?.queued ?? '—'} · 失败 {notifications?.failed ?? '—'} · 丢弃{' '}
              {notifications?.dropped ?? '—'}
            </Typography.Text>
          </Card>
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Card
            title={
              <Space size={8}>
                <SendOutlined />
                Outbox 事件
              </Space>
            }
            extra={<Link to="/operations">事件运维</Link>}
            loading={loading && !outbox}
          >
            <Statistic
              title="待发送"
              value={outbox?.pending ?? '—'}
              suffix="条"
              styles={{
                content: {
                  color: outbox && outbox.pending > 0 ? token.colorWarning : undefined
                }
              }}
            />
            <Typography.Text type="secondary" style={{ display: 'block', marginTop: 8, fontSize: 12 }}>
              计划 {outbox?.scheduled ?? '—'} · 认领 {outbox?.claimed ?? '—'} · 已发布{' '}
              {outbox?.published ?? '—'}
            </Typography.Text>
          </Card>
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Card
            title={
              <Space size={8}>
                <InboxOutlined />
                Inbox 事件
              </Space>
            }
            extra={<Link to="/operations">事件运维</Link>}
            loading={loading && !inbox}
          >
            <Statistic
              title="处理中"
              value={inbox?.inProgress ?? '—'}
              suffix="条"
              styles={{
                content: {
                  color: inbox && inbox.inProgress > 0 ? token.colorWarning : undefined
                }
              }}
            />
            <Typography.Text type="secondary" style={{ display: 'block', marginTop: 8, fontSize: 12 }}>
              已完成 {inbox?.completed ?? '—'}
            </Typography.Text>
          </Card>
        </Col>
      </Row>

      <EndpointSummaryCard key={refreshKey} />

      <Typography.Paragraph type="secondary" style={{ marginTop: 16, marginBottom: 0 }}>
        {updatedAt
          ? `数据更新于 ${updatedAt.toLocaleTimeString('zh-CN', { hour12: false })}`
          : '正在加载系统状态…'}
      </Typography.Paragraph>
    </PageContainer>
  );
}
