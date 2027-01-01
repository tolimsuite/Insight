import { ArrowLeftOutlined, ReloadOutlined, SaveOutlined } from '@ant-design/icons';
import type { PlatformConfigResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage, isApiErrorCode } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { platformLabel } from '@/utils/platforms';
import { App, Button, Card, Empty, Form, Skeleton, Space, Tag, Typography } from 'antd';
import { Link, useParams } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { ConfigPatchFields } from '../components/config-patch-fields';
import { PlatformBadge } from '../components/platform-badge';
import { useConfigFormOptions } from '../hooks/use-config-form-options';
import { configPatchFormToRequest, configPatchToFormValues } from '../model';
import type { ConfigPatchFormValues } from '../model';

export default function ConfigPlatformDetailPage(): ReactElement {
  const { message, modal } = App.useApp();
  const params = useParams<{ platform?: string }>();
  const platform = params.platform ?? '';
  const [form] = Form.useForm<ConfigPatchFormValues>();
  const [config, setConfig] = useState<PlatformConfigResponse>();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string>();
  const options = useConfigFormOptions();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!platform) {
        setError('缺少平台标识。');
        setLoading(false);
        return;
      }
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.configuration.getPlatformConfig({ platform });
        setConfig(response.data);
        form.resetFields();
        form.setFieldsValue(configPatchToFormValues(response.data.config));
        setError(undefined);
      } catch (reason) {
        if (isApiErrorCode(reason, 'PLATFORM_CONFIG_NOT_FOUND')) {
          setConfig(undefined);
          form.resetFields();
          setError(undefined);
        } else {
          setError(getApiErrorMessage(reason, '无法加载平台配置覆盖。'));
        }
      } finally {
        setLoading(false);
      }
    },
    [form, platform]
  );

  useEffect(() => {
    setConfig(undefined);
    form.resetFields();
  }, [form, platform]);

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-config-platform-detail-error',
    title: '平台覆盖加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-config-platform-detail-options-error',
    title: '配置选项加载失败',
    error: options.error,
    onRetry: () => void options.reload(),
    type: 'warning'
  });

  const handleSave = async (): Promise<void> => {
    if (!platform) {
      return;
    }
    let values: ConfigPatchFormValues;
    try {
      values = await form.validateFields();
    } catch {
      return;
    }
    const built = configPatchFormToRequest(values);
    if (!built.ok) {
      message.error(built.error);
      return;
    }
    setSaving(true);
    try {
      const response = await apiClient.configuration.updatePlatformConfig({
        platform,
        platformConfigRequest: { config: built.value }
      });
      setConfig(response.data);
      form.resetFields();
      form.setFieldsValue(configPatchToFormValues(response.data.config));
      message.success('平台配置覆盖已保存');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存平台配置覆盖失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  const handleReset = (): void => {
    form.resetFields();
    form.setFieldsValue(configPatchToFormValues(config?.config ?? {}));
  };

  const handleClear = (): void => {
    form.resetFields();
  };

  const handleDelete = (): void => {
    if (!platform) {
      return;
    }
    modal.confirm({
      title: `删除“${platformLabel(platform)}”的配置覆盖？`,
      content: '删除后该平台将继承全局配置。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        setDeleting(true);
        try {
          await apiClient.configuration.deletePlatformConfig({ platform });
          setConfig(undefined);
          form.resetFields();
          message.success('平台配置覆盖已删除');
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除平台配置覆盖失败，请稍后重试。'));
        } finally {
          setDeleting(false);
        }
      }
    });
  };

  return (
    <PageContainer
      title={platform ? `平台覆盖 · ${platformLabel(platform)}` : '平台覆盖'}
      subTitle="编辑该平台的配置补丁，留空字段表示继承全局或使用默认值"
      extra={[
        <Button key="back" icon={<ArrowLeftOutlined />}>
          <Link to="/config/platforms">返回平台列表</Link>
        </Button>,
        <Button key="refresh" icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      ]}
    >
      <ConfigBreadcrumb
        items={[
          { title: '平台覆盖', to: '/config/platforms' },
          { title: platform ? platformLabel(platform) : '平台详情' }
        ]}
      />
      {loading && !config ? (
        <Card>
          <Skeleton active paragraph={{ rows: 8 }} />
        </Card>
      ) : !platform || (!config && error) ? (
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该平台。'}
          >
            <Link to="/config/platforms">
              <Button type="primary">返回平台列表</Button>
            </Link>
          </Empty>
        </Card>
      ) : (
        <Card
          title={<PlatformBadge platform={platform} />}
          extra={
            <Space>
              {config ? <Tag color="success">已配置覆盖</Tag> : <Tag>暂无覆盖（继承全局）</Tag>}
              {config?.updatedAt ? (
                <Typography.Text type="secondary">
                  更新于 {formatDateTime(config.updatedAt)}
                </Typography.Text>
              ) : null}
            </Space>
          }
        >
          {config ? null : (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description="该平台当前没有配置覆盖，填写后保存即可创建"
              style={{ marginBottom: 16 }}
            />
          )}
          <Form form={form} layout="vertical">
            <ConfigPatchFields
              accounts={options.accounts}
              schedules={options.schedules}
              proxies={options.proxies}
            />
          </Form>
          <Space style={{ marginTop: 16 }} wrap>
            <Button type="primary" icon={<SaveOutlined />} loading={saving} onClick={() => void handleSave()}>
              保存覆盖
            </Button>
            <Button disabled={saving || deleting} onClick={handleReset}>
              重置修改
            </Button>
            <Button disabled={saving || deleting} onClick={handleClear}>
              清空字段
            </Button>
            <Button danger disabled={!config || saving} loading={deleting} onClick={handleDelete}>
              删除覆盖
            </Button>
          </Space>
        </Card>
      )}
    </PageContainer>
  );
}
