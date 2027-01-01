import type { WorkflowRequest } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App } from 'antd';
import { useNavigate } from '@umijs/max';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

import { WorkflowFormCard } from '../components/workflow-form-card';
import { WORKFLOW_ROUTES } from '../routes';

export default function WorkflowCreatePage(): ReactElement {
  const navigate = useNavigate();
  const { message } = App.useApp();

  const handleSubmit = async (request: WorkflowRequest): Promise<void> => {
    try {
      const response = await apiClient.workflows.createWorkflow({ workflowRequest: request });
      message.success('工作流已创建');
      navigate(WORKFLOW_ROUTES.workflowDetail(response.data.id));
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '创建工作流失败，请稍后重试。'));
    }
  };

  return (
    <PageContainer
      title="新建工作流"
      subTitle="定义后处理步骤、并发与重试策略"
      showBack
      onBack={() => navigate(WORKFLOW_ROUTES.workflows)}
    >
      <WorkflowFormCard
        submitText="创建工作流"
        onBack={() => navigate(WORKFLOW_ROUTES.workflows)}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
