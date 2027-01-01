import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { SavedProxyRequest, SavedProxyResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { App, Button, Card, Empty, Space, Table, Tag } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { ProxyFormModal } from './proxy-form-modal';

export function ProxiesPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<SavedProxyResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<SavedProxyResponse>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.configuration.listProxies({ page, size });
        setItems(response.data.items);
        setTotal(response.data.total);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载代理列表。'));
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
    key: 'mgt-config-proxies-error',
    title: '代理列表加载失败',
    error,
    onRetry: () => void load()
  });

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (proxy: SavedProxyResponse): void => {
    setEditing(proxy);
    setModalOpen(true);
  };

  const handleSubmit = async (request: SavedProxyRequest): Promise<void> => {
    try {
      if (editing) {
        await apiClient.configuration.updateProxy({
          id: editing.id,
          savedProxyRequest: request
        });
        message.success('代理已更新');
      } else {
        await apiClient.configuration.createProxy({ savedProxyRequest: request });
        message.success('代理已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存代理失败，请稍后重试。'));
    }
  };

  const handleDelete = (proxy: SavedProxyResponse): void => {
    modal.confirm({
      title: `删除代理“${proxy.name}”？`,
      content: '引用该代理的配置或账号需要自行调整。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.configuration.deleteProxy({ id: proxy.id });
          message.success('代理已删除');
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除代理失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<SavedProxyResponse>['columns'] = [
    { title: '名称', dataIndex: 'name', width: 180 },
    {
      title: '地址',
      key: 'address',
      render: (_, record) => (
        <span style={{ fontFamily: 'monospace' }}>
          {record.scheme}://{record.host}:{record.port}
        </span>
      )
    },
    {
      title: '用户名',
      dataIndex: 'username',
      width: 160,
      render: (value: string | null | undefined) => value || '—'
    },
    {
      title: '密码',
      dataIndex: 'hasPassword',
      width: 110,
      render: (value: boolean) =>
        value ? <Tag color="success">已配置</Tag> : <Tag>未设置</Tag>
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
        title="代理"
        extra={
          <Space>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
              新建代理
            </Button>
          </Space>
        }
      >
        <Table<SavedProxyResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 900 }}
          locale={{
            emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无代理" />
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
      <ProxyFormModal
        open={modalOpen}
        proxy={editing}
        onCancel={() => {
          setModalOpen(false);
          setEditing(undefined);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
