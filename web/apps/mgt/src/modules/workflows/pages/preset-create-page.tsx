import type { OperationPresetRequest } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App } from 'antd';
import { useNavigate } from '@umijs/max';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

import { PresetFormCard } from '../components/preset-form-card';
import { WORKFLOW_ROUTES } from '../routes';

export default function PresetCreatePage(): ReactElement {
  const navigate = useNavigate();
  const { message } = App.useApp();

  const handleSubmit = async (request: OperationPresetRequest): Promise<void> => {
    try {
      const response = await apiClient.workflows.createWorkflowPreset({
        operationPresetRequest: request
      });
      message.success('操作预设已创建');
      navigate(WORKFLOW_ROUTES.presetDetail(response.data.id));
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '创建操作预设失败，请稍后重试。'));
    }
  };

  return (
    <PageContainer
      title="新建操作预设"
      subTitle="配置可复用的单步骤处理器参数"
      showBack
      onBack={() => navigate(WORKFLOW_ROUTES.presets)}
    >
      <PresetFormCard
        submitText="创建预设"
        onBack={() => navigate(WORKFLOW_ROUTES.presets)}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
