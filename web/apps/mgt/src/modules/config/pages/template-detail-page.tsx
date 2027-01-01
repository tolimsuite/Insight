import { ArrowLeftOutlined, ReloadOutlined } from '@ant-design/icons';
import type { ConfigTemplateRequest, ConfigTemplateResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { platformLabel } from '@/utils/platforms';
import { App, Button, Card, Empty, Skeleton, Space, Tag, Typography } from 'antd';
import { Link, useNavigate, useParams } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { TemplateEditor } from '../components/template-editor';
import { useConfigFormOptions } from '../hooks/use-config-form-options';

export default function ConfigTemplateDetailPage(): ReactElement {
  const { message, modal } = App.useApp();
  const navigate = useNavigate();
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const [template, setTemplate] = useState<ConfigTemplateResponse>();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string>();
  const options = useConfigFormOptions();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!id) {
        setError('缺少模板 ID。');
        setLoading(false);
        return;
      }
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.configuration.getConfigTemplate({ id });
        setTemplate(response.data);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载配置模板。'));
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
    key: 'mgt-config-template-detail-error',
    title: '配置模板加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-config-template-detail-options-error',
    title: '配置选项加载失败',
    error: options.error,
    onRetry: () => void options.reload(),
    type: 'warning'
  });

  const handleSave = async (request: ConfigTemplateRequest): Promise<void> => {
    if (!id) {
      return;
    }
    setSaving(true);
    try {
      const response = await apiClient.configuration.updateConfigTemplate({
        id,
        configTemplateRequest: request
      });
      setTemplate(response.data);
      message.success('配置模板已更新');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存配置模板失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = (): void => {
    if (!id || !template) {
      return;
    }
    modal.confirm({
      title: `删除模板“${template.name}”？`,
      content: '已绑定该模板的房间在下次解析配置时将不再使用该模板。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        setDeleting(true);
        try {
          await apiClient.configuration.deleteConfigTemplate({ id });
          message.success('配置模板已删除');
          navigate('/config/templates');
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除配置模板失败，请稍后重试。'));
        } finally {
          setDeleting(false);
        }
      }
    });
  };

  return (
    <PageContainer
      title={template ? `配置模板 · ${template.name}` : '配置模板详情'}
      subTitle="编辑模板名称、平台限制与配置补丁"
      extra={[
        <Button key="back" icon={<ArrowLeftOutlined />}>
          <Link to="/config/templates">返回模板列表</Link>
        </Button>,
        <Button key="refresh" icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      ]}
    >
      <ConfigBreadcrumb
        items={[
          { title: '配置模板', to: '/config/templates' },
          { title: template?.name ?? '模板详情' }
        ]}
      />
      {loading && !template ? (
        <Card>
          <Skeleton active paragraph={{ rows: 8 }} />
        </Card>
      ) : !template ? (
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该配置模板。'}
          >
            <Link to="/config/templates">
              <Button type="primary">返回模板列表</Button>
            </Link>
          </Empty>
        </Card>
      ) : (
        <Card
          extra={
            <Space>
              {template.platform ? <Tag>{platformLabel(template.platform)}</Tag> : <Tag>全部平台</Tag>}
              {template.updatedAt ? (
                <Typography.Text type="secondary">
                  更新于 {formatDateTime(template.updatedAt)}
                </Typography.Text>
              ) : null}
            </Space>
          }
        >
          <TemplateEditor
            template={template}
            accounts={options.accounts}
            schedules={options.schedules}
            proxies={options.proxies}
            saving={saving}
            deleting={deleting}
            submitText="保存修改"
            backTo="/config/templates"
            onSave={handleSave}
            onDelete={handleDelete}
          />
        </Card>
      )}
    </PageContainer>
  );
}
