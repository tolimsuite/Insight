import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { RecordingScheduleRequest, RecordingScheduleResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { App, Button, Card, Empty, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { formatWeeklyWindows } from '../model';
import { ScheduleFormModal } from './schedule-form-modal';

export function SchedulesPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<RecordingScheduleResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<RecordingScheduleResponse>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.configuration.listSchedules({ page, size });
        setItems(response.data.items);
        setTotal(response.data.total);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载录制时段。'));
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
    key: 'mgt-config-schedules-error',
    title: '录制时段加载失败',
    error,
    onRetry: () => void load()
  });

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (schedule: RecordingScheduleResponse): void => {
    setEditing(schedule);
    setModalOpen(true);
  };

  const handleSubmit = async (request: RecordingScheduleRequest): Promise<void> => {
    try {
      if (editing) {
        await apiClient.configuration.updateSchedule({
          id: editing.id,
          recordingScheduleRequest: request
        });
        message.success('录制时段已更新');
      } else {
        await apiClient.configuration.createSchedule({
          recordingScheduleRequest: request
        });
        message.success('录制时段已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存录制时段失败，请稍后重试。'));
    }
  };

  const handleDelete = (schedule: RecordingScheduleResponse): void => {
    modal.confirm({
      title: `删除录制时段“${schedule.name}”？`,
      content: '绑定了该时段的配置在下次解析时将不再使用该时段。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.configuration.deleteSchedule({ id: schedule.id });
          message.success('录制时段已删除');
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除录制时段失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<RecordingScheduleResponse>['columns'] = [
    { title: '名称', dataIndex: 'name', width: 180 },
    {
      title: '状态',
      dataIndex: 'enabled',
      width: 90,
      render: (enabled: boolean) =>
        enabled ? <Tag color="success">启用</Tag> : <Tag>停用</Tag>
    },
    {
      title: '每周窗口',
      dataIndex: 'weeklyWindows',
      render: (windows: RecordingScheduleResponse['weeklyWindows']) => formatWeeklyWindows(windows)
    },
    {
      title: 'Cron',
      key: 'cron',
      width: 200,
      render: (_, record) =>
        record.cronExpression ? (
          <Typography.Text code>
            {record.cronExpression}
            {record.cronTimezone ? ` (${record.cronTimezone})` : ''}
          </Typography.Text>
        ) : (
          '—'
        )
    },
    {
      title: '分类',
      dataIndex: 'categories',
      width: 160,
      render: (categories: string[]) =>
        categories.length > 0 ? (
          <Space size={4} wrap>
            {categories.map((category) => (
              <Tag key={category}>{category}</Tag>
            ))}
          </Space>
        ) : (
          '全部'
        )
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
      width: 140,
      render: (_, record) => (
        <Space size={4}>
          <Button type="link" size="small" onClick={() => openEdit(record)}>
            编辑
          </Button>
          <Button type="link" size="small" danger onClick={() => handleDelete(record)}>
            删除
          </Button>
        </Space>
      )
    }
  ];

  return (
    <>
      <Card
        title="录制时段"
        extra={
          <Space>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
              新建时段
            </Button>
          </Space>
        }
      >
        <Table<RecordingScheduleResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1100 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无录制时段" />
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
      <ScheduleFormModal
        open={modalOpen}
        schedule={editing}
        onCancel={() => {
          setModalOpen(false);
          setEditing(undefined);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
