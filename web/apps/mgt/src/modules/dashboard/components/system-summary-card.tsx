import { NotificationOutlined } from '@ant-design/icons';
import type {
  InboxStatsResponse,
  NotificationStatsResponse,
  OutboxStatsResponse
} from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { Card, Col, Row, Space, Statistic, Typography } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

export function SystemSummaryCard(): ReactElement {
  const [notifications, setNotifications] = useState<NotificationStatsResponse>();
  const [outbox, setOutbox] = useState<OutboxStatsResponse>();
  const [inbox, setInbox] = useState<InboxStatsResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const seqRef = useRef(0);

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    const seq = ++seqRef.current;
    if (showSpinner) {
      setLoading(true);
    }
    const [notificationsResult, outboxResult, inboxResult] = await Promise.allSettled([
      apiClient.notifications.getNotificationStats(),
      apiClient.operations.getOutboxOperations({ page: 1, size: 1 }),
      apiClient.operations.getInboxOperations({ page: 1, size: 1 })
    ]);
    if (seq !== seqRef.current) {
      return;
    }
    const errors: string[] = [];
    if (notificationsResult.status === 'fulfilled') {
      setNotifications(notificationsResult.value.data);
    } else {
      errors.push(`通知：${getApiErrorMessage(notificationsResult.reason)}`);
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
    setLoading(false);
  }, []);

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(false), 30_000);
    return () => window.clearInterval(timer);
  }, [load]);

  useErrorNotification({
    key: 'mgt-dashboard-system-error',
    title: '系统汇总加载失败',
    error,
    onRetry: () => void load(),
    type: 'warning'
  });

  return (
    <Card
      title={
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
          <NotificationOutlined />
          系统与通知
        </span>
      }
      style={{ marginTop: 16 }}
      extra={
        <Space size={12}>
          <Link to="/notifications">通知中心</Link>
          <Link to="/operations">事件运维</Link>
        </Space>
      }
      loading={loading && !notifications && !outbox && !inbox}
    >
      <Row gutter={[16, 16]}>
        <Col xs={24} sm={12} xl={6}>
          <Statistic title="通知已投递" value={notifications?.delivered ?? '—'} suffix="次" />
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Statistic title="通知失败" value={notifications?.failed ?? '—'} suffix="次" />
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Statistic title="Outbox 待发送" value={outbox?.pending ?? '—'} suffix="条" />
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Statistic title="Inbox 处理中" value={inbox?.inProgress ?? '—'} suffix="条" />
        </Col>
      </Row>
      {notifications || outbox || inbox ? (
        <Typography.Text type="secondary" style={{ display: 'block', marginTop: 12 }}>
          通知入队 {notifications?.queued ?? '—'} · 丢弃 {notifications?.dropped ?? '—'} · Outbox
          已发布 {outbox?.published ?? '—'} · Inbox 已完成 {inbox?.completed ?? '—'}
        </Typography.Text>
      ) : null}
    </Card>
  );
}
