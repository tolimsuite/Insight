import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { ConfigTemplateResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { platformLabel } from '@/utils/platforms';
import { App, Button, Card, Empty, Space, Table, Tag } from 'antd';
import type { TableProps } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { ConfigSummaryTags } from '../components/config-summary-tags';
import { useConfigFormOptions } from '../hooks/use-config-form-options';

export default function ConfigTemplatesPage(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<ConfigTemplateResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const options = useConfigFormOptions();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.configuration.listConfigTemplates({ page, size });
        setItems(response.data.items);
        setTotal(response.data.total);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载配置模板。'));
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
    key: 'mgt-config-templates-error',
    title: '配置模板加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-config-templates-options-error',
    title: '配置选项加载失败',
    error: options.error,
    onRetry: () => void options.reload(),
    type: 'warning'
  });

  const handleDelete = (template: ConfigTemplateResponse): void => {
    const performDelete = async (): Promise<void> => {
      try {
        await apiClient.configuration.deleteConfigTemplate({ id: template.id });
        message.success('配置模板已删除');
        if (page > 1 && items.length === 1) {
          setPage(page - 1);
        } else {
          await load();
        }
      } catch (reason) {
        message.error(getApiErrorMessage(reason, '删除配置模板失败，请稍后重试。'));
      }
    };

    modal.confirm({
      title: `删除模板“${template.name}”？`,
      content: '已绑定该模板的房间在下次解析配置时将不再使用该模板。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: performDelete
    });
  };

  const lookup = {
    accounts: options.accounts,
    schedules: options.schedules,
    proxies: options.proxies
  };

  const columns: TableProps<ConfigTemplateResponse>['columns'] = [
    {
      title: '模板名称',
      dataIndex: 'name',
      width: 220,
      render: (_, record) => <Link to={`/config/templates/${record.id}`}>{record.name}</Link>
    },
    {
      title: '平台限制',
      dataIndex: 'platform',
      width: 130,
      render: (value: string | null | undefined) =>
        value ? <Tag>{platformLabel(value)}</Tag> : <Tag>全部平台</Tag>
    },
    {
      title: '配置摘要',
      dataIndex: 'config',
      render: (_, record) => <ConfigSummaryTags config={record.config} lookup={lookup} />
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
      width: 160,
      render: (_, record) => (
        <Space size={8}>
          <Link to={`/config/templates/${record.id}`}>编辑</Link>
          <Button
            type="link"
            size="small"
            danger
            style={{ padding: 0 }}
            onClick={() => handleDelete(record)}
          >
            删除
          </Button>
        </Space>
      )
    }
  ];

  return (
    <PageContainer
      title="配置模板"
      subTitle="管理可复用的配置模板，并将模板绑定到房间以覆盖平台与全局配置"
      extra={[
        <Button key="refresh" icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>,
        <Link key="create" to="/config/templates/create">
          <Button type="primary" icon={<PlusOutlined />}>
            新建模板
          </Button>
        </Link>
      ]}
    >
      <ConfigBreadcrumb items={[{ title: '配置模板' }]} />
      <Card>
        <Table<ConfigTemplateResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1000 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无配置模板" />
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
    </PageContainer>
  );
}
