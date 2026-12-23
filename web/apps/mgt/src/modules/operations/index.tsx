import type {
  DeadLetterListResponse,
  DeadLetterResponse,
  InboxOperationsResponse,
  InboxRecordResponse,
  OutboxOperationsResponse,
  OutboxRecordResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@ant-design/pro-components';
import { Alert, App, Button, Card, Col, Empty, Row, Skeleton, Statistic, Table, Tag, Typography } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

export default function OperationsPage(): ReactElement {
  const { message, modal } = App.useApp();
  const [outbox, setOutbox] = useState<OutboxOperationsResponse>();
  const [inbox, setInbox] = useState<InboxOperationsResponse>();
  const [deadLetters, setDeadLetters] = useState<DeadLetterListResponse>();
  const [outboxPage, setOutboxPage] = useState(1);
  const [inboxPage, setInboxPage] = useState(1);
  const [loading, setLoading] = useState(true);
  const [replaying, setReplaying] = useState(false);
  const [error, setError] = useState<string>();

  const load = useCallback(async (): Promise<void> => {
    setLoading(true);
    const [outboxResult, inboxResult, deadResult] = await Promise.allSettled([
      apiClient.operations.getOutboxOperations({ page: outboxPage, size: 20 }),
      apiClient.operations.getInboxOperations({ page: inboxPage, size: 20 }),
      apiClient.operations.listDeadLetters({ limit: 50 })
    ]);
    const errors: string[] = [];
    if (outboxResult.status === 'fulfilled') setOutbox(outboxResult.value.data);
    else errors.push(`Outbox：${getApiErrorMessage(outboxResult.reason)}`);
    if (inboxResult.status === 'fulfilled') setInbox(inboxResult.value.data);
    else errors.push(`Inbox：${getApiErrorMessage(inboxResult.reason)}`);
    if (deadResult.status === 'fulfilled') setDeadLetters(deadResult.value.data);
    else errors.push(`死信队列：${getApiErrorMessage(deadResult.reason)}`);
    setError(errors.length > 0 ? errors.join('；') : undefined);
    setLoading(false);
  }, [inboxPage, outboxPage]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleReplay = (): void => {
    modal.confirm({
      title: '重放死信消息？',
      content: '会向主交换机重新发布最多 50 条有效的死信消息；无效消息会保留在死信队列。',
      okText: '重放',
      cancelText: '取消',
      onOk: async () => {
        setReplaying(true);
        try {
          const response = await apiClient.operations.replayDeadLetters({
            replayDeadLettersRequest: { limit: 50 }
          });
          message.success(
            `已重放 ${response.data.replayed} 条，跳过 ${response.data.skipped} 条`
          );
          await load();
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '重放失败，请稍后重试。'));
        } finally {
          setReplaying(false);
        }
      }
    });
  };

  if (loading && !outbox && !inbox) {
    return (
      <PageContainer title="事件运维">
        <Card><Skeleton active paragraph={{ rows: 8 }} /></Card>
      </PageContainer>
    );
  }

  const outboxCounts = outbox?.counts;
  const inboxCounts = inbox?.counts;

  return (
    <PageContainer
      title="事件运维"
      subTitle="检查事件投递状态，必要时重放死信消息"
      extra={
        <Button
          danger
          disabled={!deadLetters || deadLetters.count === 0}
          loading={replaying}
          onClick={handleReplay}
        >
          重放死信消息
        </Button>
      }
    >
      {error && (
        <Alert
          showIcon
          type="warning"
          title="部分运维数据加载失败"
          description={error}
          style={{ marginBottom: 16 }}
          action={<Button size="small" onClick={() => void load()}>重试</Button>}
        />
      )}

      <Row gutter={[16, 16]}>
        <Col xs={24} sm={12} xl={6}><Card><Statistic title="Outbox 待发送" value={outboxCounts?.pending ?? 0} /></Card></Col>
        <Col xs={24} sm={12} xl={6}><Card><Statistic title="Outbox 已发布" value={outboxCounts?.published ?? 0} /></Card></Col>
        <Col xs={24} sm={12} xl={6}><Card><Statistic title="Inbox 处理中" value={inboxCounts?.inProgress ?? 0} /></Card></Col>
        <Col xs={24} sm={12} xl={6}><Card><Statistic title="Inbox 已完成" value={inboxCounts?.completed ?? 0} /></Card></Col>
      </Row>

      <Card title="Outbox 发件箱" style={{ marginTop: 16 }}>
        <Table<OutboxRecordResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={outbox?.items ?? []}
          scroll={{ x: 900 }}
          locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无 outbox 记录" /> }}
          pagination={{
            current: outboxPage,
            pageSize: 20,
            total: outbox?.total ?? 0,
            onChange: setOutboxPage,
            showSizeChanger: false
          }}
          columns={[
            { title: '事件类型', dataIndex: 'eventType', width: 230 },
            { title: '消息 ID', dataIndex: 'messageId', ellipsis: true },
            { title: '尝试次数', dataIndex: 'attempts', width: 90 },
            { title: '可认领时间', dataIndex: 'availableAt', width: 180, render: (value: string) => formatDateTime(value) },
            { title: '最后错误', dataIndex: 'lastError', render: (value: string | null | undefined) => value ?? '—' },
            {
              title: '发布状态',
              dataIndex: 'publishedAt',
              width: 160,
              render: (value: string | null | undefined) =>
                value ? <Tag color="success">已发布</Tag> : <Tag color="processing">待处理</Tag>
            }
          ]}
        />
      </Card>

      <Card title="Inbox 收件箱" style={{ marginTop: 16 }}>
        <Table<InboxRecordResponse>
          rowKey="messageId"
          size="small"
          loading={loading}
          dataSource={inbox?.items ?? []}
          scroll={{ x: 760 }}
          locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无 inbox 记录" /> }}
          pagination={{
            current: inboxPage,
            pageSize: 20,
            total: inbox?.total ?? 0,
            onChange: setInboxPage,
            showSizeChanger: false
          }}
          columns={[
            { title: '消费者', dataIndex: 'consumerName', width: 200 },
            { title: '消息 ID', dataIndex: 'messageId', ellipsis: true },
            { title: '认领时间', dataIndex: 'claimedAt', width: 180, render: (value: string) => formatDateTime(value) },
            {
              title: '完成状态',
              dataIndex: 'completedAt',
              width: 160,
              render: (value: string | null | undefined) =>
                value ? <Tag color="success">已完成</Tag> : <Tag color="processing">处理中</Tag>
            }
          ]}
        />
      </Card>

      <Card
        title={`死信队列（${deadLetters?.count ?? 0}）`}
        style={{ marginTop: 16 }}
        extra={<Typography.Text type="secondary">只读检查，点击展开查看原始消息</Typography.Text>}
      >
        <Table<DeadLetterResponse>
          rowKey={(record) => record.messageId ?? record.payload}
          size="small"
          loading={loading}
          dataSource={deadLetters?.items ?? []}
          pagination={false}
          expandable={{
            expandedRowRender: (record) => (
              <pre style={{ margin: 0, whiteSpace: 'pre-wrap', wordBreak: 'break-all' }}>{record.payload}</pre>
            )
          }}
          locale={{ emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无死信消息" /> }}
          columns={[
            { title: '事件类型', dataIndex: 'eventType', render: (value: string | null | undefined) => value ?? '—' },
            { title: '消息 ID', dataIndex: 'messageId', ellipsis: true, render: (value: string | null | undefined) => value ?? '—' },
            { title: '重试次数', dataIndex: 'retryCount', width: 100 },
            { title: '已重新投递', dataIndex: 'redelivered', width: 110, render: (value: boolean) => value ? '是' : '否' }
          ]}
        />
      </Card>
    </PageContainer>
  );
}
