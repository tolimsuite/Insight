import { ReloadOutlined, SaveOutlined } from '@ant-design/icons';
import type { GlobalConfigResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { App, Button, Card, Form, Skeleton, Space, Typography } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { useConfigFormOptions } from '../hooks/use-config-form-options';
import { configPatchFormToRequest, configPatchToFormValues } from '../model';
import type { ConfigPatchFormValues } from '../model';
import { ConfigPatchFields } from './config-patch-fields';

export function GlobalConfigPanel(): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<ConfigPatchFormValues>();
  const [config, setConfig] = useState<GlobalConfigResponse>();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string>();
  const options = useConfigFormOptions();

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const configResponse = await apiClient.configuration.getGlobalConfig();
        setConfig(configResponse.data);
        form.resetFields();
        form.setFieldsValue(configPatchToFormValues(configResponse.data.config));
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载全局配置。'));
      } finally {
        setLoading(false);
      }
    },
    [form]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-config-global-error',
    title: '全局配置加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-config-global-options-error',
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
      const response = await apiClient.configuration.updateGlobalConfig({
        globalConfigRequest: { config: built.value }
      });
      setConfig(response.data);
      form.resetFields();
      form.setFieldsValue(configPatchToFormValues(response.data.config));
      message.success('全局配置已保存');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存全局配置失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  if (!config && loading) {
    return (
      <Card>
        <Skeleton active paragraph={{ rows: 8 }} />
      </Card>
    );
  }

  return (
    <Card
      title="全局配置"
      extra={
        <Space>
          {config?.updatedAt ? (
            <Typography.Text type="secondary">更新于 {formatDateTime(config.updatedAt)}</Typography.Text>
          ) : null}
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
        </Space>
      }
    >
      <Form form={form} layout="vertical">
        <ConfigPatchFields
          accounts={options.accounts}
          schedules={options.schedules}
          proxies={options.proxies}
        />
        <Button
          type="primary"
          icon={<SaveOutlined />}
          loading={saving}
          onClick={() => void handleSave()}
        >
          保存全局配置
        </Button>
      </Form>
    </Card>
  );
}
