import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { OperationPresetResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Empty, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { Link, useNavigate } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';
import { hasMorePageTotal } from '@/utils/pagination';

import { processorConfigSummary, processorLabel } from '../model';
import { WORKFLOW_ROUTES } from '../routes';

export default function WorkflowPresetsPage(): ReactElement {
  const navigate = useNavigate();
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<OperationPresetResponse[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.workflows.listWorkflowPresets({ page, size });
        setItems(response.data.items);
        setHasMore(response.data.hasMore);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载操作预设。'));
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
    key: 'mgt-workflow-presets-error',
    title: '操作预设加载失败',
    error,
    onRetry: () => void load()
  });

  const handleDelete = (preset: OperationPresetResponse): void => {
    modal.confirm({
      title: `删除操作预设“${preset.name}”？`,
      content: '删除后不影响已保存工作流中的步骤配置。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.workflows.deleteWorkflowPreset({ id: preset.id });
          message.success('操作预设已删除');
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除操作预设失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<OperationPresetResponse>['columns'] = [
    {
      title: '预设',
      key: 'name',
      width: 260,
      render: (_, preset) => (
        <div>
          <Space size={6} wrap>
            <Link to={WORKFLOW_ROUTES.presetDetail(preset.id)}>
              <Typography.Text strong>{preset.name}</Typography.Text>
            </Link>
            {preset.builtIn ? <Tag color="blue">内置</Tag> : <Tag>自定义</Tag>}
          </Space>
          {preset.description ? (
            <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
              {preset.description}
            </Typography.Text>
          ) : null}
        </div>
      )
    },
    {
      title: '处理器',
      dataIndex: 'processor',
      width: 200,
      render: (value: string) => <Tag>{processorLabel(value)}</Tag>
    },
    {
      title: '配置摘要',
      key: 'config',
      render: (_, preset) => (
        <Typography.Text type="secondary" style={{ fontSize: 12 }}>
          {processorConfigSummary(preset.config)}
        </Typography.Text>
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
      render: (_, preset) => (
        <Space size={4}>
          <Link to={WORKFLOW_ROUTES.presetDetail(preset.id)}>编辑</Link>
          <Button type="link" size="small" danger onClick={() => handleDelete(preset)}>
            删除
          </Button>
        </Space>
      )
    }
  ];

  return (
    <PageContainer
      title="操作预设"
      subTitle="管理可复用的单步骤处理器配置"
      extra={
        <Space wrap>
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
          <Button
            type="primary"
            icon={<PlusOutlined />}
            onClick={() => navigate(WORKFLOW_ROUTES.presetCreate)}
          >
            新建预设
          </Button>
        </Space>
      }
    >
      <Card title="操作预设">
        <Table<OperationPresetResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1000 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无操作预设" />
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
    </PageContainer>
  );
}
