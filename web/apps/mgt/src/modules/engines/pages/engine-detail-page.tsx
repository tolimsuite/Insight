import { ArrowLeftOutlined, ReloadOutlined } from '@ant-design/icons';
import type { EngineConfigRequest, EngineConfigResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Empty, Skeleton, Space, Tag, Typography } from 'antd';
import { Link, useNavigate, useParams } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { EngineBreadcrumb } from '../components/engine-breadcrumb';
import { EngineEditor } from '../components/engine-editor';
import { formatEngineScope } from '../model';

export default function EngineDetailPage(): ReactElement {
  const { message, modal } = App.useApp();
  const navigate = useNavigate();
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const [engineConfig, setEngineConfig] = useState<EngineConfigResponse>();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string>();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!id) {
        setError('缺少引擎配置档案 ID。');
        setLoading(false);
        return;
      }
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.engines.getEngineConfig({ id });
        setEngineConfig(response.data);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载引擎配置档案。'));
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
    key: 'mgt-engines-detail-error',
    title: '引擎配置档案加载失败',
    error,
    onRetry: () => void load()
  });

  const handleSave = async (request: EngineConfigRequest): Promise<void> => {
    if (!id) {
      return;
    }
    setSaving(true);
    try {
      const response = await apiClient.engines.updateEngineConfig({
        id,
        engineConfigRequest: request
      });
      setEngineConfig(response.data);
      message.success('引擎配置档案已更新');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存引擎配置失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = (): void => {
    if (!id || !engineConfig) {
      return;
    }
    modal.confirm({
      title: `删除引擎配置档案“${engineConfig.name}”？`,
      content: '删除后该范围将回退到更通用的引擎配置。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        setDeleting(true);
        try {
          await apiClient.engines.deleteEngineConfig({ id });
          message.success('引擎配置档案已删除');
          navigate('/config/engines');
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除引擎配置档案失败，请稍后重试。'));
        } finally {
          setDeleting(false);
        }
      }
    });
  };

  return (
    <PageContainer
      title={engineConfig ? `引擎配置 · ${engineConfig.name}` : '引擎配置详情'}
      subTitle="编辑生效范围与引擎参数，保存后立即用于后续录制与下载解析"
      extra={[
        <Button key="back" icon={<ArrowLeftOutlined />}>
          <Link to="/config/engines">返回引擎列表</Link>
        </Button>,
        <Button key="refresh" icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      ]}
    >
      <EngineBreadcrumb items={[{ title: engineConfig?.name ?? '档案详情' }]} />
      {loading && !engineConfig ? (
        <Card>
          <Skeleton active paragraph={{ rows: 8 }} />
        </Card>
      ) : !engineConfig ? (
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该引擎配置档案。'}
          >
            <Link to="/config/engines">
              <Button type="primary">返回引擎列表</Button>
            </Link>
          </Empty>
        </Card>
      ) : (
        <Card
          extra={
            <Space wrap>
              <Tag color="blue">
                {formatEngineScope(engineConfig.scopeKind, engineConfig.scopeRef)}
              </Tag>
              {engineConfig.updatedAt ? (
                <Typography.Text type="secondary">
                  更新于 {formatDateTime(engineConfig.updatedAt)}
                </Typography.Text>
              ) : null}
            </Space>
          }
        >
          <EngineEditor
            engineConfig={engineConfig}
            saving={saving}
            deleting={deleting}
            submitText="保存修改"
            backTo="/config/engines"
            onSave={handleSave}
            onDelete={handleDelete}
          />
        </Card>
      )}
    </PageContainer>
  );
}
