import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type {
  PlatformAccountRequest,
  PlatformAccountResponse,
  SavedProxyResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { platformLabel } from '@/utils/platforms';
import { App, Button, Card, Empty, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { accountPurposeSummary, accountSecretSummary, proxyRouteLabel } from '../model';
import { AccountFormModal } from './account-form-modal';

export function AccountsPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<PlatformAccountResponse[]>([]);
  const [proxies, setProxies] = useState<SavedProxyResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<PlatformAccountResponse>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const [accountsResponse, proxiesResponse] = await Promise.all([
          apiClient.configuration.listAccounts({ page, size }),
          apiClient.configuration.listProxies({ page: 1, size: 100 })
        ]);
        setItems(accountsResponse.data.items);
        setTotal(accountsResponse.data.total);
        setProxies(proxiesResponse.data.items);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载平台账号。'));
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
    key: 'mgt-config-accounts-error',
    title: '平台账号加载失败',
    error,
    onRetry: () => void load()
  });

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (account: PlatformAccountResponse): void => {
    setEditing(account);
    setModalOpen(true);
  };

  const handleSubmit = async (request: PlatformAccountRequest): Promise<void> => {
    try {
      if (editing) {
        await apiClient.configuration.updateAccount({
          id: editing.id,
          platformAccountRequest: request
        });
        message.success('平台账号已更新');
      } else {
        await apiClient.configuration.createAccount({ platformAccountRequest: request });
        message.success('平台账号已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存平台账号失败，请稍后重试。'));
    }
  };

  const handleDelete = (account: PlatformAccountResponse): void => {
    modal.confirm({
      title: `删除账号“${account.name}”？`,
      content: '引用该账号的固定账号或账号池策略需要自行调整。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.configuration.deleteAccount({ id: account.id });
          message.success('平台账号已删除');
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除平台账号失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<PlatformAccountResponse>['columns'] = [
    {
      title: '账号',
      key: 'name',
      width: 200,
      render: (_, account) => (
        <div>
          <Typography.Text strong>{account.name}</Typography.Text>
          <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
            {platformLabel(account.platform)} · 优先级 {account.priority}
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
      title: '用途',
      dataIndex: 'usePurpose',
      width: 170,
      render: (value: PlatformAccountResponse['usePurpose']) => accountPurposeSummary(value)
    },
    {
      title: '代理路由',
      dataIndex: 'proxyRoute',
      width: 190,
      render: (value: PlatformAccountResponse['proxyRoute']) => proxyRouteLabel(value, proxies)
    },
    {
      title: '密钥',
      key: 'secrets',
      width: 190,
      render: (_, account) => accountSecretSummary(account)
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
        title="平台账号"
        extra={
          <Space>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
              新建账号
            </Button>
          </Space>
        }
      >
        <Table<PlatformAccountResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1150 }}
          locale={{
            emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无平台账号" />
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
      <AccountFormModal
        open={modalOpen}
        account={editing}
        proxies={proxies}
        onCancel={() => {
          setModalOpen(false);
          setEditing(undefined);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
