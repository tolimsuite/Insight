import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { WorkflowResponse } from '@insight/api-client';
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

import { processorLabel, stageLabel, workflowUpdatedAt } from '../model';
import { WORKFLOW_ROUTES } from '../routes';

export default function WorkflowsPage(): ReactElement {
  const navigate = useNavigate();
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<WorkflowResponse[]>([]);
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
      width: 280,
      render: (_, workflow) => (
        <div>
          <Link to={WORKFLOW_ROUTES.workflowDetail(workflow.id)}>
            <Typography.Text strong>{workflow.name}</Typography.Text>
          </Link>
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
      width: 260,
      render: (steps: WorkflowResponse['steps']) =>
        steps.length === 0 ? (
          <Tag>无步骤</Tag>
        ) : (
          <Space size={4} wrap>
            <Tag color="default">{steps.length} 步</Tag>
            {steps.slice(0, 3).map((step) => (
              <Tag key={step.id || step.processor}>{processorLabel(step.processor ?? '')}</Tag>
            ))}
            {steps.length > 3 ? <Tag>+{steps.length - 3}</Tag> : null}
          </Space>
        )
    },
    {
      title: '更新时间',
      key: 'updatedAt',
      width: 180,
      render: (_, workflow) => {
        const updatedAt = workflowUpdatedAt(workflow);
        return updatedAt ? formatDateTime(updatedAt) : '—';
      }
    },
    {
      title: '操作',
      key: 'actions',
      width: 140,
      render: (_, workflow) => (
        <Space size={4}>
          <Link to={WORKFLOW_ROUTES.workflowDetail(workflow.id)}>编辑</Link>
          <Button type="link" size="small" danger onClick={() => handleDelete(workflow)}>
            删除
          </Button>
        </Space>
      )
    }
  ];

  return (
    <PageContainer
      title="工作流"
      subTitle="定义后处理工作流、步骤配置与触发阶段"
      extra={
        <Space wrap>
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
          <Button
            type="primary"
            icon={<PlusOutlined />}
            onClick={() => navigate(WORKFLOW_ROUTES.workflowCreate)}
          >
            新建工作流
          </Button>
        </Space>
      }
    >
      <Card title="工作流定义">
        <Table<WorkflowResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1050 }}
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
    </PageContainer>
  );
}
