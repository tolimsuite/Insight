import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { WorkflowRequest, WorkflowResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { hasMorePageTotal } from '@/utils/pagination';
import { App, Button, Card, Empty, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { processorLabel, stageLabel } from '../model';
import { WorkflowEditorModal } from './workflow-editor-modal';

export function WorkflowsPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<WorkflowResponse[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<WorkflowResponse>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.workflows.listWorkflows({ page, size });
        setItems(response.data.items);
        setHasMore(response.data.hasMore);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载工作流定义。'));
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
    key: 'mgt-workflows-list-error',
    title: '工作流加载失败',
    error,
    onRetry: () => void load()
  });

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (workflow: WorkflowResponse): void => {
    setEditing(workflow);
    setModalOpen(true);
  };

  const handleSubmit = async (request: WorkflowRequest): Promise<void> => {
    try {
      if (editing) {
        await apiClient.workflows.updateWorkflow({
          id: editing.id,
          workflowRequest: request
        });
        message.success('工作流已更新');
      } else {
        await apiClient.workflows.createWorkflow({ workflowRequest: request });
        message.success('工作流已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存工作流失败，请稍后重试。'));
    }
  };

  const handleDelete = (workflow: WorkflowResponse): void => {
    modal.confirm({
      title: `删除工作流“${workflow.name}”？`,
      content: '已创建的任务保留其工作流快照，但后续不能再使用该定义创建任务。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.workflows.deleteWorkflow({ id: workflow.id });
          message.success('工作流已删除');
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除工作流失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<WorkflowResponse>['columns'] = [
    {
      title: '工作流',
      key: 'name',
      width: 240,
      render: (_, workflow) => (
        <div>
          <Typography.Text strong>{workflow.name}</Typography.Text>
          {workflow.description ? (
            <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
              {workflow.description}
            </Typography.Text>
          ) : null}
        </div>
      )
    },
    {
      title: '触发阶段',
      dataIndex: 'triggerStage',
      width: 190,
      render: (value: string) => <Tag color="blue">{stageLabel(value)}</Tag>
    },
    {
      title: '步骤',
      dataIndex: 'steps',
      render: (steps: WorkflowResponse['steps']) =>
        steps.length === 0 ? (
          <Tag>无步骤</Tag>
        ) : (
          <Space size={4} wrap>
            {steps.slice(0, 4).map((step) => (
              <Tag key={step.id || step.processor}>{processorLabel(step.processor ?? '')}</Tag>
            ))}
            {steps.length > 4 ? <Tag>+{steps.length - 4}</Tag> : null}
          </Space>
        )
    },
    {
      title: '设置',
      key: 'settings',
      width: 190,
      render: (_, workflow) => (
        <Typography.Text type="secondary" style={{ fontSize: 12 }}>
          并发 {workflow.settings.maxConcurrency ?? '—'} · 重试{' '}
          {workflow.settings.retry?.maxAttempts ?? 1} 次
          {workflow.settings.timeoutSecs ? ` · 超时 ${workflow.settings.timeoutSecs}s` : ''}
        </Typography.Text>
      )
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
        title="工作流定义"
        extra={
          <Space>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
              新建工作流
            </Button>
          </Space>
        }
      >
        <Table<WorkflowResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1000 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无后处理工作流" />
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
      <WorkflowEditorModal
        open={modalOpen}
        workflow={editing}
        onCancel={() => {
          setModalOpen(false);
          setEditing(undefined);
        }}
        onSubmit={handleSubmit}
      />
    </>
  );
}
