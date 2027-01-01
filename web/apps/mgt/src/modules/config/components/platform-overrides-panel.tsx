import type { PlatformConfigResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage, isApiErrorCode } from '@insight/site-utils';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { App, Button, Card, Empty, Form, Select, Skeleton, Space, Tag, Typography } from 'antd';
import type { ReactElement } from 'react';
import { useCallback, useEffect, useState } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { useConfigFormOptions } from '../hooks/use-config-form-options';
import { configPatchFormToRequest, configPatchToFormValues } from '../model';
import type { ConfigPatchFormValues } from '../model';
import { ConfigPatchFields } from './config-patch-fields';

export function PlatformOverridesPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [form] = Form.useForm<ConfigPatchFormValues>();
  const [platform, setPlatform] = useState('douyin');
  const [config, setConfig] = useState<PlatformConfigResponse>();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string>();
  const options = useConfigFormOptions();

  const load = useCallback(
    async (targetPlatform: string): Promise<void> => {
      setLoading(true);
      try {
        const response = await apiClient.configuration.getPlatformConfig({
          platform: targetPlatform
        });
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
    [form]
  );

  useEffect(() => {
    void load(platform);
  }, [load, platform]);

  useErrorNotification({
    key: 'mgt-config-platform-error',
    title: '平台覆盖加载失败',
    error,
    onRetry: () => void load(platform)
  });
  useErrorNotification({
    key: 'mgt-config-platform-options-error',
    title: '配置选项加载失败',
    error: options.error,
    onRetry: () => void options.reload(),
    type: 'warning'
  });

  const handleSave = async (): Promise<void> => {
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

  const handleDelete = (): void => {
    modal.confirm({
      title: '删除该平台的配置覆盖？',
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
    <Card
      title="平台覆盖"
      extra={
        config?.updatedAt ? (
          <Typography.Text type="secondary">更新于 {formatDateTime(config.updatedAt)}</Typography.Text>
        ) : null
      }
    >
      <Space wrap style={{ marginBottom: 16 }}>
        <Select
          showSearch
          optionFilterProp="label"
          style={{ width: 260 }}
          value={platform}
          options={PLATFORM_OPTIONS}
          onChange={(value: string) => {
            setPlatform(value);
            setConfig(undefined);
            form.resetFields();
          }}
        />
        {config ? (
          <Tag color="success">已配置覆盖</Tag>
        ) : (
          <Tag>暂无覆盖（继承全局）</Tag>
        )}
      </Space>
      {loading && !config ? (
        <Skeleton active paragraph={{ rows: 8 }} />
      ) : (
        <>
          <Typography.Paragraph type="secondary">
            编辑该平台的配置补丁，留空字段表示继承全局或使用默认值。
          </Typography.Paragraph>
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
          <Space style={{ marginTop: 16 }}>
            <Button loading={loading} onClick={() => void load(platform)}>
              重新读取
            </Button>
            <Button type="primary" loading={saving} onClick={() => void handleSave()}>
              保存覆盖
            </Button>
            <Button danger disabled={!config} loading={deleting} onClick={handleDelete}>
              删除覆盖
            </Button>
          </Space>
        </>
      )}
    </Card>
  );
}
