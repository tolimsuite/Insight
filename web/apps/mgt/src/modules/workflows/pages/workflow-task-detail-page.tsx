import { ReloadOutlined } from '@ant-design/icons';
import type { WorkflowTaskDetailResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Empty, Skeleton, Space } from 'antd';
import { Link, useNavigate, useParams } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { useVisibleInterval } from '@/hooks/use-visible-interval';
import { apiClient } from '@/requests';

import { TaskDetailContent } from '../components/task-detail-content';
import { isActiveTaskStatus } from '../model';
import { WORKFLOW_ROUTES } from '../routes';

export default function WorkflowTaskDetailPage(): ReactElement {
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const navigate = useNavigate();
  const { message, modal } = App.useApp();
  const [detail, setDetail] = useState<WorkflowTaskDetailResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!id) {
        setError('缺少任务 ID。');
        setLoading(false);
        return;
      }
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.workflows.getWorkflowTask({ id });
        setDetail(response.data);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载任务详情。'));
      } finally {
        setLoading(false);
      }
    },
    [id]
  );

  useEffect(() => {
    void load();
  }, [load]);

  const task = detail?.task;
  const active = Boolean(task && isActiveTaskStatus(task.status));

  useVisibleInterval(
    () => {
      void load(false);
    },
    4000,
    active
  );

  useErrorNotification({
    key: 'mgt-workflow-task-detail-page-error',
    title: '任务详情加载失败',
    error,
    onRetry: () => void load()
  });

  const handleCancel = (): void => {
    if (!task) {
      return;
    }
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

  if (loading && !detail) {
    return (
      <PageContainer
        title="任务详情"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.tasks)}
      >
        <Card>
          <Skeleton active paragraph={{ rows: 8 }} />
        </Card>
      </PageContainer>
    );
  }

  if (!detail) {
    return (
      <PageContainer
        title="任务详情"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.tasks)}
      >
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该工作流任务。'}
          >
            <Link to={WORKFLOW_ROUTES.tasks}>
              <Button type="primary">返回任务列表</Button>
            </Link>
          </Empty>
        </Card>
      </PageContainer>
    );
  }

  return (
    <PageContainer
      title={`任务 ${detail.task.id}`}
      subTitle={`${detail.task.workflowName} · 详情`}
      showBack
      onBack={() => navigate(WORKFLOW_ROUTES.tasks)}
      extra={
        <Space wrap>
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
          {isActiveTaskStatus(detail.task.status) ? (
            <Button danger onClick={handleCancel}>
              取消任务
            </Button>
          ) : null}
        </Space>
      }
    >
      <Card>
        <TaskDetailContent detail={detail} />
      </Card>
    </PageContainer>
  );
}
