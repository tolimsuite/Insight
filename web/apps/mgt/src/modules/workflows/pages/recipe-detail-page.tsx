import { ReloadOutlined } from '@ant-design/icons';
import type { RecipeRequest, RecipeResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Empty, Skeleton } from 'antd';
import { Link, useNavigate, useParams } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { RecipeFormCard } from '../components/recipe-form-card';
import { WORKFLOW_ROUTES } from '../routes';

export default function RecipeDetailPage(): ReactElement {
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const navigate = useNavigate();
  const { message, modal } = App.useApp();
  const [recipe, setRecipe] = useState<RecipeResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!id) {
        setError('缺少配方 ID。');
        setLoading(false);
        return;
      }
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.workflows.getWorkflowRecipe({ id });
        setRecipe(response.data);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载配方详情。'));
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
    key: 'mgt-workflow-recipe-detail-error',
    title: '配方加载失败',
    error,
    onRetry: () => void load()
  });

  const handleSubmit = async (request: RecipeRequest): Promise<void> => {
    try {
      const response = await apiClient.workflows.updateWorkflowRecipe({
        id,
        recipeRequest: request
      });
      setRecipe(response.data);
      message.success('配方已更新');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存配方失败，请稍后重试。'));
    }
  };

  const handleDelete = (): void => {
    if (!recipe) {
      return;
    }
    modal.confirm({
      title: `删除工作流配方“${recipe.name}”？`,
      content: '删除后不会再通过该配方自动触发多阶段工作流。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.workflows.deleteWorkflowRecipe({ id: recipe.id });
          message.success('配方已删除');
          navigate(WORKFLOW_ROUTES.recipes);
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除配方失败，请稍后重试。'));
        }
      }
    });
  };

  if (loading && !recipe) {
    return (
      <PageContainer
        title="编辑配方"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.recipes)}
      >
        <Card>
          <Skeleton active paragraph={{ rows: 8 }} />
        </Card>
      </PageContainer>
    );
  }

  if (!recipe) {
    return (
      <PageContainer
        title="编辑配方"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.recipes)}
      >
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该配方。'}
          >
            <Link to={WORKFLOW_ROUTES.recipes}>
              <Button type="primary">返回配方列表</Button>
            </Link>
          </Empty>
        </Card>
      </PageContainer>
    );
  }

  return (
    <PageContainer
      title={recipe.name}
      subTitle={`配方 · ${recipe.stages.length} 个阶段${recipe.builtIn ? ' · 内置' : ''}`}
      showBack
      onBack={() => navigate(WORKFLOW_ROUTES.recipes)}
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      <RecipeFormCard
        recipe={recipe}
        submitText="保存修改"
        onBack={() => navigate(WORKFLOW_ROUTES.recipes)}
        onDelete={handleDelete}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
