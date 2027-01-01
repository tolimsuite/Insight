import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type {
  CreateWorkflowTaskRequest,
  WorkflowResponse,
  WorkflowTaskResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { App, Button, Card, Empty, Progress, Select, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { useVisibleInterval } from '@/hooks/use-visible-interval';
import { apiClient } from '@/requests';

import {
  TASK_STATUS_OPTIONS,
  TRIGGER_STAGE_OPTIONS,
  hasActiveWorkflowTasks,
  isActiveTaskStatus,
  stageLabel,
  taskProgressPercent,
  taskProgressSummary,
  taskStatusTag
} from '../model';
import { WORKFLOW_ROUTES } from '../routes';
import { CreateTaskModal } from './create-task-modal';

export function TasksPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<WorkflowTaskResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [statusFilter, setStatusFilter] = useState<string | undefined>();
  const [stageFilter, setStageFilter] = useState<string | undefined>();
  const [workflowFilter, setWorkflowFilter] = useState<string | undefined>();
  const [workflows, setWorkflows] = useState<WorkflowResponse[]>([]);
  const [workflowsError, setWorkflowsError] = useState<string>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [createOpen, setCreateOpen] = useState(false);

  const loadWorkflows = useCallback(async (): Promise<void> => {
    try {
      const response = await apiClient.workflows.listWorkflows({ page: 1, size: 100 });
      setWorkflows(response.data.items);
      setWorkflowsError(undefined);
    } catch (reason) {
      setWorkflowsError(getApiErrorMessage(reason, '无法加载工作流列表。'));
    }
  }, []);

  useEffect(() => {
    void loadWorkflows();
  }, [loadWorkflows]);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.workflows.listWorkflowTasks({
          page,
          size,
          status: statusFilter || undefined,
          stage: stageFilter || undefined,
          workflowId: workflowFilter || undefined
        });
        setItems(response.data.items);
        setTotal(response.data.total);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载工作流任务。'));
      } finally {
        setLoading(false);
      }
    },
    [page, size, stageFilter, statusFilter, workflowFilter]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useVisibleInterval(
    () => {
      void load(false);
    },
    4000,
    hasActiveWorkflowTasks(items)
  );

  useErrorNotification({
    key: 'mgt-workflow-tasks-error',
    title: '工作流任务加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-workflow-task-options-error',
    title: '工作流选项加载失败',
    error: workflowsError,
    onRetry: () => void loadWorkflows(),
    type: 'warning'
  });

  const handleCreate = async (request: CreateWorkflowTaskRequest): Promise<void> => {
    try {
      await apiClient.workflows.createWorkflowTask({ createWorkflowTaskRequest: request });
      message.success('工作流任务已创建并排队');
      setCreateOpen(false);
      if (page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '创建任务失败，请稍后重试。'));
    }
  };

  const handleCancel = (task: WorkflowTaskResponse): void => {
    modal.confirm({
      title: '取消该工作流任务？',
      content: `任务“${task.workflowName}”${isActiveTaskStatus(task.status) ? '将停止执行' : ''}。`,
      okText: '取消任务',
      cancelText: '返回',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.workflows.cancelWorkflowTask({ id: task.id });
          message.success('已请求取消任务');
          await load(false);
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '取消任务失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<WorkflowTaskResponse>['columns'] = [
    {
      title: '工作流',
      key: 'workflow',
      width: 200,
      render: (_, task) => (
        <div>
          {task.workflowId ? (
            <Link to={WORKFLOW_ROUTES.workflowDetail(task.workflowId)}>{task.workflowName}</Link>
          ) : (
            <Typography.Text strong>{task.workflowName}</Typography.Text>
          )}
          <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
            {stageLabel(task.stage)}
          </Typography.Text>
        </div>
      )
    },
    {
      title: '状态',
      dataIndex: 'status',
      width: 100,
      render: (value: string) => {
        const tag = taskStatusTag(value);
        return <Tag color={tag.color}>{tag.label}</Tag>;
      }
    },
    {
      title: '进度',
      key: 'progress',
      width: 230,
      render: (_, task) => (
        <div>
          <Progress
            percent={taskProgressPercent(task.progress)}
            size="small"
            status={task.status === 'failed' ? 'exception' : undefined}
          />
          <Typography.Text type="secondary" style={{ fontSize: 12 }}>
            {taskProgressSummary(task.progress)}
          </Typography.Text>
        </div>
      )
    },
    {
      title: '创建时间',
      dataIndex: 'createdAt',
      width: 180,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '失败原因',
      dataIndex: 'failure',
      ellipsis: true,
      render: (value: string | null | undefined) => value || '—'
    },
    {
      title: '操作',
      key: 'actions',
      width: 140,
      render: (_, task) => (
        <Space size={4}>
          <Link to={WORKFLOW_ROUTES.taskDetail(task.id)}>详情</Link>
          {isActiveTaskStatus(task.status) ? (
            <Button type="link" size="small" danger onClick={() => handleCancel(task)}>
              取消
            </Button>
          ) : null}
        </Space>
      )
    }
  ];

  return (
    <>
      <Card
        title="工作流任务"
        extra={
          <Space wrap>
            <Select
              allowClear
              style={{ width: 140 }}
              placeholder="全部状态"
              value={statusFilter}
              options={TASK_STATUS_OPTIONS}
              onChange={(value: string | undefined) => {
                setStatusFilter(value);
                setPage(1);
              }}
            />
            <Select
              allowClear
              style={{ width: 180 }}
              placeholder="全部触发阶段"
              value={stageFilter}
              options={TRIGGER_STAGE_OPTIONS}
              onChange={(value: string | undefined) => {
                setStageFilter(value);
                setPage(1);
              }}
            />
            <Select
              allowClear
              showSearch
              optionFilterProp="label"
              style={{ width: 220 }}
              placeholder="全部工作流"
              value={workflowFilter}
              options={workflows.map((workflow) => ({
                value: workflow.id,
                label: workflow.name
              }))}
              onChange={(value: string | undefined) => {
                setWorkflowFilter(value);
                setPage(1);
              }}
            />
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button type="primary" icon={<PlusOutlined />} onClick={() => setCreateOpen(true)}>
              新建任务
            </Button>
          </Space>
        }
      >
        <Table<WorkflowTaskResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1050 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无工作流任务" />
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
      <CreateTaskModal
        open={createOpen}
        workflows={workflows}
        onCancel={() => setCreateOpen(false)}
        onSubmit={handleCreate}
      />
    </>
  );
}
