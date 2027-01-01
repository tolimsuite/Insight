import type { RecipeRequest } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App } from 'antd';
import { useNavigate } from '@umijs/max';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

import { RecipeFormCard } from '../components/recipe-form-card';
import { WORKFLOW_ROUTES } from '../routes';

export default function RecipeCreatePage(): ReactElement {
  const navigate = useNavigate();
  const { message } = App.useApp();

  const handleSubmit = async (request: RecipeRequest): Promise<void> => {
    try {
      const response = await apiClient.workflows.createWorkflowRecipe({
        recipeRequest: request
      });
      message.success('配方已创建');
      navigate(WORKFLOW_ROUTES.recipeDetail(response.data.id));
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '创建配方失败，请稍后重试。'));
    }
  };

  return (
    <PageContainer
      title="新建配方"
      subTitle="按触发阶段组合工作流定义"
      showBack
      onBack={() => navigate(WORKFLOW_ROUTES.recipes)}
    >
      <RecipeFormCard
        submitText="创建配方"
        onBack={() => navigate(WORKFLOW_ROUTES.recipes)}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
