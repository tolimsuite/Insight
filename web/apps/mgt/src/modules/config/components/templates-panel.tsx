import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type {
  ConfigTemplateRequest,
  ConfigTemplateResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { platformLabel } from '@/utils/platforms';
import { App, Button, Card, Empty, Space, Table, Tag } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { useConfigFormOptions } from '../hooks/use-config-form-options';
import { ConfigSummaryTags } from './config-summary-tags';
import { TemplateFormModal } from './template-form-modal';

export function TemplatesPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<ConfigTemplateResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<ConfigTemplateResponse>();
  const options = useConfigFormOptions();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const templatesResponse = await apiClient.configuration.listConfigTemplates({ page, size });
        setItems(templatesResponse.data.items);
        setTotal(templatesResponse.data.total);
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

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (template: ConfigTemplateResponse): void => {
    setEditing(template);
    setModalOpen(true);
  };

  const handleSubmit = async (request: ConfigTemplateRequest): Promise<void> => {
    try {
      if (editing) {
        await apiClient.configuration.updateConfigTemplate({
          id: editing.id,
          configTemplateRequest: request
        });
        message.success('配置模板已更新');
      } else {
        await apiClient.configuration.createConfigTemplate({
          configTemplateRequest: request
        });
        message.success('配置模板已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存配置模板失败，请稍后重试。'));
    }
  };

  const handleDelete = (template: ConfigTemplateResponse): void => {
    modal.confirm({
      title: `删除模板“${template.name}”？`,
      content: '已绑定该模板的房间在下次解析配置时将不再使用该模板。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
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
      }
    });
  };

  const columns: TableProps<ConfigTemplateResponse>['columns'] = [
    {
      title: '模板名称',
      dataIndex: 'name',
      width: 220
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
      render: (_, record) => (
        <ConfigSummaryTags
          config={record.config}
          lookup={{
            accounts: options.accounts,
            schedules: options.schedules,
            proxies: options.proxies
          }}
        />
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
        title="配置模板"
        extra={
          <Space>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
              新建模板
            </Button>
          </Space>
        }
      >
        <Table<ConfigTemplateResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 900 }}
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
      <TemplateFormModal
        open={modalOpen}
        template={editing}
        accounts={options.accounts}
        schedules={options.schedules}
        proxies={options.proxies}
        onCancel={() => {
          setModalOpen(false);
          setEditing(undefined);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
