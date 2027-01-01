import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { RecipeResponse } from '@insight/api-client';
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

import { stageLabel } from '../model';
import { WORKFLOW_ROUTES } from '../routes';

export default function WorkflowRecipesPage(): ReactElement {
  const navigate = useNavigate();
  const { message, modal } = App.useApp();
  const [items, setItems] = useState<RecipeResponse[]>([]);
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
        const response = await apiClient.workflows.listWorkflowRecipes({ page, size });
        setItems(response.data.items);
        setHasMore(response.data.hasMore);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载工作流配方。'));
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
    key: 'mgt-workflow-recipes-error',
    title: '配方加载失败',
    error,
    onRetry: () => void load()
  });

  const handleDelete = (recipe: RecipeResponse): void => {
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
          if (page > 1 && items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除配方失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<RecipeResponse>['columns'] = [
    {
      title: '配方',
      key: 'name',
      width: 260,
      render: (_, recipe) => (
        <div>
          <Space size={6} wrap>
            <Link to={WORKFLOW_ROUTES.recipeDetail(recipe.id)}>
              <Typography.Text strong>{recipe.name}</Typography.Text>
            </Link>
            {recipe.builtIn ? <Tag color="blue">内置</Tag> : <Tag>自定义</Tag>}
          </Space>
          {recipe.description ? (
            <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
              {recipe.description}
            </Typography.Text>
          ) : null}
        </div>
      )
    },
    {
      title: '阶段与工作流',
      key: 'stages',
      render: (_, recipe) =>
        recipe.stages.length === 0 ? (
          <Tag>无阶段</Tag>
        ) : (
          <Space size={[4, 4]} wrap>
            {recipe.stages.map((entry) => (
              <Tag key={entry.stage} color="blue">
                {stageLabel(entry.stage)} · {entry.workflow.name}（{entry.workflow.steps.length} 步）
              </Tag>
            ))}
          </Space>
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
      render: (_, recipe) => (
        <Space size={4}>
          <Link to={WORKFLOW_ROUTES.recipeDetail(recipe.id)}>编辑</Link>
          <Button type="link" size="small" danger onClick={() => handleDelete(recipe)}>
            删除
          </Button>
        </Space>
      )
    }
  ];

  return (
    <PageContainer
      title="配方"
      subTitle="将多个触发阶段的后处理工作流组合为可复用配方"
      extra={
        <Space wrap>
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
          <Button
            type="primary"
            icon={<PlusOutlined />}
            onClick={() => navigate(WORKFLOW_ROUTES.recipeCreate)}
          >
            新建配方
          </Button>
        </Space>
      }
    >
      <Card title="工作流配方">
        <Table<RecipeResponse>
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={columns}
          scroll={{ x: 1050 }}
          locale={{
            emptyText: (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无工作流配方" />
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
