import { ReloadOutlined } from '@ant-design/icons';
import type { NotificationEventResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { hasMorePageTotal } from '@/utils/pagination';
import {
  App,
  Button,
  Card,
  Descriptions,
  Drawer,
  Empty,
  Space,
  Table,
  Tag,
  Typography
} from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import {
  categoryLabel,
  eventKindLabel,
  notificationPriorityLabel,
  priorityTagColor
} from '../model';

export function EventsPanel(): ReactElement {
  const { message } = App.useApp();
  const [items, setItems] = useState<NotificationEventResponse[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [detail, setDetail] = useState<NotificationEventResponse>();
  const [detailLoading, setDetailLoading] = useState(false);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.notifications.listNotificationEvents({ page, size });
        setItems(response.data.items);
        setHasMore(response.data.hasMore);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载通知事件。'));
      } finally {
        setLoading(false);
      }
    },
    [page, size]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-notifications-events-error',
    title: '通知事件加载失败',
    error,
    onRetry: () => void load()
  });

  const openDetail = async (event: NotificationEventResponse): Promise<void> => {
    setDetail(event);
    setDrawerOpen(true);
    setDetailLoading(true);
    try {
      const response = await apiClient.notifications.getNotificationEvent({ id: event.id });
      setDetail(response.data);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '加载事件详情失败，已显示列表中的摘要。'));
    } finally {
      setDetailLoading(false);
    }
  };

  const columns: TableProps<NotificationEventResponse>['columns'] = [
    {
      title: '发生时间',
      dataIndex: 'occurredAt',
      width: 180,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '事件',
      key: 'kind',
      width: 200,
      render: (_, event) => (
        <div>
          <Typography.Text strong>{event.title}</Typography.Text>
          <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
            {eventKindLabel(event.kind)} · {event.kind}
          </Typography.Text>
        </div>
      )
    },
    {
      title: '分类',
      dataIndex: 'category',
      width: 100,
      render: (value: string) => <Tag>{categoryLabel(value)}</Tag>
    },
    {
      title: '优先级',
      dataIndex: 'priority',
      width: 120,
      render: (value: number) => (
        <Tag color={priorityTagColor(value)}>
          {value} · {notificationPriorityLabel(value)}
        </Tag>
      )
    },
    {
      title: '语言',
      dataIndex: 'language',
      width: 90
    },
    {
      title: '正文',
      dataIndex: 'body',
      ellipsis: true
    },
    {
      title: '操作',
      key: 'actions',
      width: 100,
      render: (_, event) => (
        <Button type="link" size="small" onClick={() => void openDetail(event)}>
          查看详情
        </Button>
      )
    }
  ];

  return (
    <Card
      title="通知事件日志"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      <Table<NotificationEventResponse>
        rowKey="id"
        size="small"
        loading={loading}
        dataSource={items}
        columns={columns}
        scroll={{ x: 1050 }}
        locale={{
          emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无通知事件" />
        }}
        pagination={{
          current: page,
          pageSize: size,
          total: hasMorePageTotal(page, size, items.length, hasMore),
          showSizeChanger: true,
          onChange: (nextPage, nextSize) => {
            setPage(nextSize === size ? nextPage : 1);
            setSize(nextSize);
          }
        }}
      />
      <Drawer
        open={drawerOpen}
        onClose={() => setDrawerOpen(false)}
        title="通知事件详情"
        width={620}
        loading={detailLoading}
      >
        {detail ? (
          <>
            <Descriptions column={1} size="small" bordered>
              <Descriptions.Item label="事件 ID">
                <Typography.Text copyable>{detail.id}</Typography.Text>
              </Descriptions.Item>
              <Descriptions.Item label="事件类型">
                {eventKindLabel(detail.kind)}（{detail.kind}）
              </Descriptions.Item>
              <Descriptions.Item label="分类">{categoryLabel(detail.category)}</Descriptions.Item>
              <Descriptions.Item label="优先级">
                {detail.priority} · {notificationPriorityLabel(detail.priority)}
              </Descriptions.Item>
              <Descriptions.Item label="语言">{detail.language}</Descriptions.Item>
              <Descriptions.Item label="发生时间">{formatDateTime(detail.occurredAt)}</Descriptions.Item>
              <Descriptions.Item label="标题">{detail.title}</Descriptions.Item>
              <Descriptions.Item label="正文">{detail.body}</Descriptions.Item>
            </Descriptions>
            <Typography.Title level={5} style={{ marginTop: 16 }}>
              结构化数据
            </Typography.Title>
            <pre
              style={{
                margin: 0,
                padding: 12,
                overflow: 'auto',
                fontSize: 12,
                whiteSpace: 'pre-wrap',
                wordBreak: 'break-all'
              }}
            >
              {JSON.stringify(detail.data, null, 2)}
            </pre>
          </>
        ) : (
          <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无事件详情" />
        )}
      </Drawer>
    </Card>
  );
}
