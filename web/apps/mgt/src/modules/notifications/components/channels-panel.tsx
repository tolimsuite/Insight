import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type {
  NotificationChannelRequest,
  NotificationChannelResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage, isApiErrorCode } from '@insight/site-utils';
import { App, Button, Card, Empty, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import {
  channelKindLabel,
  notificationPriorityLabel,
  priorityTagColor,
  subscriptionSummary
} from '../model';
import { ChannelFormModal } from './channel-form-modal';

interface ChannelsPanelProps {
  onStatsChanged?: () => void;
}

export function ChannelsPanel({ onStatsChanged }: ChannelsPanelProps): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<NotificationChannelResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<NotificationChannelResponse>();
  const [testingId, setTestingId] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.notifications.listNotificationChannels({ page, size });
        setItems(response.data.items);
        setTotal(response.data.total);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载通知渠道。'));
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
    key: 'mgt-notifications-channels-error',
    title: '通知渠道加载失败',
    error,
    onRetry: () => void load()
  });

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (channel: NotificationChannelResponse): void => {
    setEditing(channel);
    setModalOpen(true);
  };

  const handleSubmit = async (request: NotificationChannelRequest): Promise<void> => {
    try {
      if (editing) {
        await apiClient.notifications.updateNotificationChannel({
          id: editing.id,
          notificationChannelRequest: request
        });
        message.success('通知渠道已更新');
      } else {
        await apiClient.notifications.createNotificationChannel({
          notificationChannelRequest: request
        });
        message.success('通知渠道已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      onStatsChanged?.();
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存通知渠道失败，请稍后重试。'));
    }
  };

  const handleDelete = (channel: NotificationChannelResponse): void => {
    modal.confirm({
      title: `删除通知渠道“${channel.name}”？`,
      content: '删除后不再向该渠道发送通知，历史事件与投递记录仍会保留。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.notifications.deleteNotificationChannel({ id: channel.id });
          message.success('通知渠道已删除');
          onStatsChanged?.();
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除通知渠道失败，请稍后重试。'));
        }
      }
    });
  };

  const handleTest = async (channel: NotificationChannelResponse): Promise<void> => {
    setTestingId(channel.id);
    try {
      const response = await apiClient.notifications.testNotificationChannel({ id: channel.id });
      message.success(
        `测试通知已发送（状态：${response.data.status}${
          response.data.lastError ? `，${response.data.lastError}` : ''
        }）`
      );
      onStatsChanged?.();
    } catch (reason) {
      if (isApiErrorCode(reason, 'NOTIFICATION_CHANNEL_DISABLED')) {
        message.warning('该渠道已停用，请先启用后再测试。');
      } else {
        message.error(getApiErrorMessage(reason, '测试通知发送失败，请稍后重试。'));
      }
    } finally {
      setTestingId(undefined);
    }
  };

  const columns: TableProps<NotificationChannelResponse>['columns'] = [
    {
      title: '渠道',
      key: 'name',
      width: 200,
      render: (_, channel) => (
        <div>
          <Typography.Text strong>{channel.name}</Typography.Text>
          <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
            {channelKindLabel(channel.kind)}
          </Typography.Text>
        </div>
      )
    },
    {
      title: '状态',
      dataIndex: 'enabled',
      width: 90,
      render: (enabled: boolean) =>
        enabled ? <Tag color="success">启用</Tag> : <Tag>停用</Tag>
    },
    {
      title: '最低优先级',
      dataIndex: 'minPriority',
      width: 130,
      render: (priority: number) => (
        <Tag color={priorityTagColor(priority)}>
          {priority} · {notificationPriorityLabel(priority)}
        </Tag>
      )
    },
    {
      title: '语言',
      dataIndex: 'language',
      width: 100
    },
    {
      title: '订阅',
      key: 'subscriptions',
      width: 160,
      render: (_, channel) => {
        const summary = subscriptionSummary(channel.subscriptions);
        return summary === '未订阅' ? <Tag color="warning">未订阅</Tag> : summary;
      }
    },
    {
      title: '更新时间',
      dataIndex: 'updatedAt',
      width: 180,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      width: 200,
      render: (_, channel) => (
        <Space size={4}>
          <Button
            type="link"
            size="small"
            loading={testingId === channel.id}
            onClick={() => void handleTest(channel)}
          >
            测试
          </Button>
          <Button type="link" size="small" onClick={() => openEdit(channel)}>
            编辑
          </Button>
          <Button type="link" size="small" danger onClick={() => handleDelete(channel)}>
            删除
          </Button>
        </Space>
      )
    }
  ];

  return (
    <>
      <Card
        title="通知渠道"
        extra={
          <Space>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
              新建渠道
            </Button>
          </Space>
        }
      >
        <Table<NotificationChannelResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1150 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无通知渠道" />
            )
          }}
          pagination={{
            current: page,
            pageSize: size,
            total,
            showSizeChanger: true,
            onChange: (nextPage, nextSize) => {
              setPage(nextSize === size ? nextPage : 1);
              setSize(nextSize);
            }
          }}
        />
      </Card>
      <ChannelFormModal
        open={modalOpen}
        channel={editing}
        onCancel={() => {
          setModalOpen(false);
          setEditing(undefined);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
