import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { EngineConfigRequest, EngineConfigResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { hasMorePageTotal } from '@/utils/pagination';
import { App, Button, Card, Empty, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { engineConfigSummary, formatEngineScope } from '../model';
import { EngineFormModal } from './engine-form-modal';

export function EngineConfigsPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<EngineConfigResponse[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<EngineConfigResponse>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.engines.listEngineConfigs({ page, size });
        setItems(response.data.items);
        setHasMore(response.data.hasMore);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载引擎配置档案。'));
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
    key: 'mgt-engines-configs-error',
    title: '引擎配置加载失败',
    error,
    onRetry: () => void load()
  });

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (config: EngineConfigResponse): void => {
    setEditing(config);
    setModalOpen(true);
  };

  const handleSubmit = async (request: EngineConfigRequest): Promise<void> => {
    try {
      if (editing) {
        await apiClient.engines.updateEngineConfig({
          id: editing.id,
          engineConfigRequest: request
        });
        message.success('引擎配置档案已更新');
      } else {
        await apiClient.engines.createEngineConfig({ engineConfigRequest: request });
        message.success('引擎配置档案已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存引擎配置失败，请稍后重试。'));
    }
  };

  const handleDelete = (config: EngineConfigResponse): void => {
    modal.confirm({
      title: `删除引擎配置档案“${config.name}”？`,
      content: '删除后该范围将回退到更通用的引擎配置。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.engines.deleteEngineConfig({ id: config.id });
          message.success('引擎配置档案已删除');
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除引擎配置档案失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<EngineConfigResponse>['columns'] = [
    {
      title: '档案名称',
      dataIndex: 'name',
      width: 220
    },
    {
      title: '生效范围',
      key: 'scope',
      width: 230,
      render: (_, config) => (
        <Tag color="blue">{formatEngineScope(config.scopeKind, config.scopeRef)}</Tag>
      )
    },
    {
      title: '配置摘要',
      dataIndex: 'config',
      render: (value: EngineConfigResponse['config']) => (
        <Typography.Text code>{engineConfigSummary(value)}</Typography.Text>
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
        title="引擎配置档案"
        extra={
          <Space>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
              新建档案
            </Button>
          </Space>
        }
      >
        <Table<EngineConfigResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 950 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无引擎配置档案" />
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
      <EngineFormModal
        open={modalOpen}
        engineConfig={editing}
        onCancel={() => {
          setModalOpen(false);
          setEditing(undefined);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
