import { ReloadOutlined } from '@ant-design/icons';
import type { OperationPresetRequest, OperationPresetResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Empty, Skeleton } from 'antd';
import { Link, useNavigate, useParams } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { PresetFormCard } from '../components/preset-form-card';
import { processorLabel } from '../model';
import { WORKFLOW_ROUTES } from '../routes';

export default function PresetDetailPage(): ReactElement {
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const navigate = useNavigate();
  const { message, modal } = App.useApp();
  const [preset, setPreset] = useState<OperationPresetResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!id) {
        setError('缺少操作预设 ID。');
        setLoading(false);
        return;
      }
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.workflows.getWorkflowPreset({ id });
        setPreset(response.data);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载操作预设详情。'));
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
    key: 'mgt-workflow-preset-detail-error',
    title: '操作预设加载失败',
    error,
    onRetry: () => void load()
  });

  const handleSubmit = async (request: OperationPresetRequest): Promise<void> => {
    try {
      const response = await apiClient.workflows.updateWorkflowPreset({
        id,
        operationPresetRequest: request
      });
      setPreset(response.data);
      message.success('操作预设已更新');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存操作预设失败，请稍后重试。'));
    }
  };

  const handleDelete = (): void => {
    if (!preset) {
      return;
    }
    modal.confirm({
      title: `删除操作预设“${preset.name}”？`,
      content: '删除后不影响已保存工作流中的步骤配置。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.workflows.deleteWorkflowPreset({ id: preset.id });
          message.success('操作预设已删除');
          navigate(WORKFLOW_ROUTES.presets);
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除操作预设失败，请稍后重试。'));
        }
      }
    });
  };

  if (loading && !preset) {
    return (
      <PageContainer
        title="编辑操作预设"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.presets)}
      >
        <Card>
          <Skeleton active paragraph={{ rows: 6 }} />
        </Card>
      </PageContainer>
    );
  }

  if (!preset) {
    return (
      <PageContainer
        title="编辑操作预设"
        showBack
        onBack={() => navigate(WORKFLOW_ROUTES.presets)}
      >
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该操作预设。'}
          >
            <Link to={WORKFLOW_ROUTES.presets}>
              <Button type="primary">返回操作预设列表</Button>
            </Link>
          </Empty>
        </Card>
      </PageContainer>
    );
  }

  return (
    <PageContainer
      title={preset.name}
      subTitle={`操作预设 · ${processorLabel(preset.processor)}${preset.builtIn ? ' · 内置' : ''}`}
      showBack
      onBack={() => navigate(WORKFLOW_ROUTES.presets)}
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      <PresetFormCard
        preset={preset}
        submitText="保存修改"
        onBack={() => navigate(WORKFLOW_ROUTES.presets)}
        onDelete={handleDelete}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
