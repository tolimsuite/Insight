import { ReloadOutlined } from '@ant-design/icons';
import type { WorkflowRequest, WorkflowResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Empty, Skeleton } from 'antd';
import { Link, useNavigate, useParams } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { WorkflowFormCard } from '../components/workflow-form-card';
import { stageLabel } from '../model';
import { WORKFLOW_ROUTES } from '../routes';

export default function WorkflowDetailPage(): ReactElement {
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const navigate = useNavigate();
  const { message, modal } = App.useApp();
  const [workflow, setWorkflow] = useState<WorkflowResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!id) {
        setError('缺少工作流 ID。');
        setLoading(false);
        return;
      }
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.workflows.getWorkflow({ id });
        setWorkflow(response.data);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载工作流详情。'));
      } finally {
        setLoading(false);
      }
    },
    [id]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-workflow-detail-error',
    title: '工作流加载失败',
    error,
    onRetry: () => void load()
  });

  const handleSubmit = async (request: WorkflowRequest): Promise<void> => {
    try {
      const response = await apiClient.workflows.updateWorkflow({
        id,
        workflowRequest: request
      });
      setWorkflow(response.data);
      message.success('工作流已更新');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存工作流失败，请稍后重试。'));
    }
  };

  const handleDelete = (): void => {
    if (!workflow) {
      return;
    }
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
          navigate(WORKFLOW_ROUTES.workflows);
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除工作流失败，请稍后重试。'));
        }
      }
    });
  };

  if (loading && !workflow) {
    return (
      <PageContainer
        title="编辑工作流"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.workflows)}
      >
        <Card>
          <Skeleton active paragraph={{ rows: 8 }} />
        </Card>
      </PageContainer>
    );
  }

  if (!workflow) {
    return (
      <PageContainer
        title="编辑工作流"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.workflows)}
      >
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该工作流。'}
          >
            <Link to={WORKFLOW_ROUTES.workflows}>
              <Button type="primary">返回工作流列表</Button>
            </Link>
          </Empty>
        </Card>
      </PageContainer>
    );
  }

  return (
    <PageContainer
      title={workflow.name}
      subTitle={`编辑工作流 · ${stageLabel(workflow.triggerStage)}`}
      showBack
      onBack={() => navigate(WORKFLOW_ROUTES.workflows)}
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      <WorkflowFormCard
        workflow={workflow}
        submitText="保存修改"
        onBack={() => navigate(WORKFLOW_ROUTES.workflows)}
        onDelete={handleDelete}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
