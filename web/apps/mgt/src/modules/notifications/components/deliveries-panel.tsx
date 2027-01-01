import { ReloadOutlined } from '@ant-design/icons';
import type { NotificationDeliveryResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { hasMorePageTotal } from '@/utils/pagination';
import { Button, Card, Empty, Input, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { deliveryStatusTag } from '../model';

export function DeliveriesPanel(): ReactElement {
  const [items, setItems] = useState<NotificationDeliveryResponse[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [eventInput, setEventInput] = useState('');
  const [eventId, setEventId] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.notifications.listNotificationDeliveries({
          page,
          size,
          eventId: eventId || undefined
        });
        setItems(response.data.items);
        setHasMore(response.data.hasMore);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载通知投递记录。'));
      } finally {
        setLoading(false);
      }
    },
    [eventId, page, size]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-notifications-deliveries-error',
    title: '投递记录加载失败',
    error,
    onRetry: () => void load()
  });

  const columns: TableProps<NotificationDeliveryResponse>['columns'] = [
    {
      title: '创建时间',
      dataIndex: 'createdAt',
      width: 180,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '事件',
      dataIndex: 'eventId',
      width: 200,
      ellipsis: true,
      render: (value: string) => <Typography.Text copyable>{value}</Typography.Text>
    },
    {
      title: '渠道',
      dataIndex: 'channelId',
      width: 180,
      ellipsis: true
    },
    {
      title: '状态',
      dataIndex: 'status',
      width: 110,
      render: (value: string) => {
        const tag = deliveryStatusTag(value);
        return <Tag color={tag.color}>{tag.label}</Tag>;
      }
    },
    {
      title: '尝试次数',
      dataIndex: 'attempts',
      width: 90
    },
    {
      title: '投递时间',
      dataIndex: 'deliveredAt',
      width: 180,
      render: (value: string | null | undefined) => formatDateTime(value)
    },
    {
      title: '下次重试',
      dataIndex: 'nextAttemptAt',
      width: 180,
      render: (value: string | null | undefined) => formatDateTime(value)
    },
    {
      title: '最后错误',
      dataIndex: 'lastError',
      ellipsis: true,
      render: (value: string | null | undefined) => value || '—'
    }
  ];

  return (
    <Card
      title="投递记录"
      extra={
        <Space wrap>
          <Input.Search
            allowClear
            placeholder="按事件 ID 过滤"
            style={{ width: 320 }}
            value={eventInput}
            onChange={(event) => {
              setEventInput(event.target.value);
              if (!event.target.value) {
                setEventId('');
                setPage(1);
              }
            }}
            onSearch={(value) => {
              setEventId(value.trim());
              setPage(1);
            }}
          />
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
        </Space>
      }
    >
      <Table<NotificationDeliveryResponse>
        rowKey="id"
        size="small"
        loading={loading}
        dataSource={items}
        columns={columns}
        scroll={{ x: 1300 }}
        locale={{
          emptyText: (
            <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无投递记录" />
          )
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
    </Card>
  );
}
